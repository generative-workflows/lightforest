use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use gpui::{
    Axis, DefiniteLength, Edges, EntityId, Modifiers, Overflow, Pixels, Point, Rgba, ScrollDelta,
    ScrollEvent, ScrollSource, TouchPhase, px, relative, rgb,
};
use lightforest_runtime::Instance;
use lightforest_runtime::mlua::{
    self, AnyUserData, Error, FromLua, FromLuaMulti, Function, IntoLua, IntoLuaMulti, Lua, Table,
    Thread, UserData, UserDataMethods, UserDataRef, Value,
};
use lightforest_ui::components::{MediaStatus, PlotSamples};
use lightforest_ui::gestures::drag::{DragEvent, DragPhase};
use lightforest_ui::layout::Columns;

use crate::icons::IconValue;
use crate::mounts::{Binding, Mounts};
use crate::tree::{BuildId, ElementTree, Flex, Layer, Layout, Node, Scroll, ScrollRequest};
use crate::{Action, Event, Measurement, ViewConnection};

// Keep the handle exactly representable as a Luau number (32 + 20 bits).
const STRIDE: u64 = 1 << 20;

struct Build {
    id: BuildId,
    nodes: Vec<Node>,
    layouts: HashMap<usize, Layout>,
    bindings: Vec<(usize, Binding)>,
    scroll_handles: Vec<(usize, AnyUserData)>,
}

impl Build {
    fn push(&mut self, node: Node, props: Option<Table>) -> mlua::Result<u64> {
        let index = self.nodes.len();
        if index as u64 >= STRIDE {
            return Err(Error::runtime("too many elements in one build"));
        }
        if let Some(props) = props {
            let layout = layout(&props)?;
            let handle = match props.raw_get("scrollHandle")? {
                Value::Nil => None,
                Value::UserData(handle) if handle.is::<ScrollHandle>() => Some(handle),
                _ => return Err(Error::runtime("expected a ui.scrollHandle()")),
            };
            let scroll = (layout.scrolls() || handle.is_some()).then(Scroll::default);
            if let Some(binding) = Binding::read(&props, scroll)? {
                self.bindings.push((index, binding));
            }
            if let Some(handle) = handle {
                self.scroll_handles.push((index, handle));
            }
            if layout != Layout::default() {
                self.layouts.insert(index, layout);
            }
        }
        self.nodes.push(node);
        Ok(u64::from(self.id.0) * STRIDE + index as u64)
    }

    fn index(&self, handle: f64) -> mlua::Result<usize> {
        let index = handle - f64::from(self.id.0) * STRIDE as f64;
        if index.fract() != 0.0 || index < 0.0 || index >= self.nodes.len() as f64 {
            return Err(Error::runtime("expected an element from the current build"));
        }
        Ok(index as usize)
    }

    fn children<T: FromLua, U>(
        &self,
        table: Table,
        read: impl Fn(T) -> mlua::Result<U>,
    ) -> mlua::Result<Vec<U>> {
        let mut children = Vec::with_capacity(table.raw_len().min(self.nodes.len()));
        table.for_each(|key: Value, item| {
            if key.as_usize() != Some(children.len() + 1) {
                return Err(Error::runtime("expected a dense array of children"));
            }
            children.push(read(item)?);
            Ok(())
        })?;
        Ok(children)
    }

    fn layer(&self, value: Value) -> mlua::Result<Layer> {
        let (handle, insets) = match value {
            Value::Table(layer) => {
                let insets: Table = layer.raw_get("insets")?;
                let edge = |key| -> mlua::Result<Option<Pixels>> {
                    match insets.raw_get::<Value>(key)? {
                        Value::Nil => Ok(None),
                        value => Ok(Some(px(finite(value, key)?))),
                    }
                };
                let edges = Edges {
                    top: edge("top")?,
                    right: edge("right")?,
                    bottom: edge("bottom")?,
                    left: edge("left")?,
                };
                (layer.raw_get("child")?, Some(edges))
            }
            value => (
                number(value).ok_or_else(|| Error::runtime("expected a stack child"))?,
                None,
            ),
        };
        Ok(Layer {
            child: self.index(handle)?,
            insets,
        })
    }

    fn publish(self, lua: &Lua, handle: f64, live: &mut LiveView) -> Result<()> {
        let root = self.index(handle)?;
        let mut tree = ElementTree {
            interactions: HashMap::with_capacity(self.bindings.len()),
            layouts: self.layouts,
            nodes: self.nodes,
            root,
        };
        let mounts = live
            .mounts
            .reconcile(lua, self.id, &mut tree, self.bindings)?;

        // A failed build or an unreachable element must leave its request intact.
        let mut seen = HashSet::new();
        let mut pending = Vec::new();
        for (index, handle) in self.scroll_handles {
            let Some(scroll) = tree
                .interactions
                .get_mut(&index)
                .and_then(|i| i.scroll.as_mut())
            else {
                continue;
            };
            ensure!(
                seen.insert(handle.to_pointer()),
                "a scroll handle can only drive one element"
            );
            let handle = handle.borrow_mut::<ScrollHandle>()?;
            if handle.pending.is_some() {
                scroll.request = handle.pending;
                pending.push(handle);
            }
        }
        if live.connection.trees.send(tree).is_ok() {
            live.mounts = mounts;
            live.render = RenderState::InFlight;
            for mut handle in pending {
                handle.pending = None;
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Callback {
    notified: bool,
}

// Instance::call may drive other coroutines while awaiting an async guest.
// Only the coroutine that entered the UI call may use its temporary state.
struct Active<T> {
    thread: Thread,
    state: T,
}

struct Invoke(Function);

pub fn initialize(lua: &Lua) -> mlua::Result<()> {
    let invoke = lua
        .load("local enter, fn = ...; enter(); return fn(select(3, ...))")
        .set_name("ui/invoke")
        .into_function()?;
    lua.set_app_data(Invoke(invoke));
    Ok(())
}

async fn invoke<T: 'static, R: FromLuaMulti>(
    instance: &mut Instance,
    function: Function,
    state: T,
    args: impl IntoLuaMulti,
) -> Result<(T, R)> {
    let lua = function
        .weak_lua()
        .try_upgrade()
        .context("view VM was dropped")?;
    let invoke = lua
        .app_data_ref::<Invoke>()
        .context("UI library missing")?
        .0
        .clone();
    let mut state = Some(state);
    let enter = lua.create_function_mut(move |lua, ()| {
        let state = state
            .take()
            .ok_or_else(|| Error::runtime("UI call already entered"))?;
        lua.set_app_data(Active {
            thread: lua.current_thread(),
            state,
        });
        Ok(())
    })?;
    let result = instance.call(invoke, (enter, function, args)).await;
    let active = lua.remove_app_data::<Active<T>>();
    let value = result?;
    Ok((active.context("UI call did not enter")?.state, value))
}

fn construct(
    lua: &Lua,
    props: Option<Table>,
    node: impl FnOnce(&Build) -> mlua::Result<Node>,
) -> mlua::Result<u64> {
    let mut active = lua
        .app_data_mut::<Active<Build>>()
        .filter(|active| active.thread == lua.current_thread())
        .ok_or_else(|| Error::runtime("elements can only be created during build"))?;
    let node = node(&active.state)?;
    active.state.push(node, props)
}

fn number(value: Value) -> Option<f64> {
    match value {
        Value::Integer(n) => Some(n as f64),
        Value::Number(n) => Some(n),
        _ => None,
    }
}

fn finite(value: Value, key: &str) -> mlua::Result<f32> {
    number(value)
        .map(|n| n as f32)
        .filter(|n| n.is_finite())
        .ok_or_else(|| Error::runtime(format!("expected a finite number for {key}")))
}

#[derive(Default)]
struct ScrollHandle {
    pending: Option<ScrollRequest>,
}

impl UserData for ScrollHandle {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method_mut("scrollTo", |_, handle, position: Table| {
            let x = finite(position.raw_get("x")?, "x")?;
            let y = finite(position.raw_get("y")?, "y")?;
            handle.pending = Some(ScrollRequest::To(Point::new(px(x), px(y))));
            Ok(())
        });
        methods.add_method_mut("scrollToBottom", |_, handle, ()| {
            handle.pending = Some(ScrollRequest::Bottom);
            Ok(())
        });
    }
}

fn columns(value: Value) -> mlua::Result<Columns> {
    if let Value::Table(props) = value {
        let min_width = finite(props.raw_get("minWidth")?, "minWidth")?;
        if min_width <= 0. {
            return Err(Error::runtime("expected a positive minWidth"));
        }
        return Ok(Columns::AutoFit {
            min_width: px(min_width),
        });
    }
    let count = number(value)
        .filter(|n| n.fract() == 0. && (1.0..=f64::from(u16::MAX)).contains(n))
        .ok_or_else(|| {
            Error::runtime("expected a positive column count or ui.autoFit(minWidth)")
        })?;
    Ok(Columns::Fixed(count as u16))
}

fn length(props: &Table, key: &str) -> mlua::Result<Option<DefiniteLength>> {
    match props.raw_get::<Value>(key)? {
        Value::Nil => Ok(None),
        Value::String(s) if s == "full" => Ok(Some(relative(1.))),
        value => {
            let pixels = finite(value, key)?;
            if pixels < 0. {
                return Err(Error::runtime(format!("expected nonnegative {key}")));
            }
            Ok(Some(px(pixels).into()))
        }
    }
}

fn overflow(props: &Table, key: &str) -> mlua::Result<Option<Overflow>> {
    match props.raw_get::<Value>(key)? {
        Value::Nil => Ok(None),
        Value::String(s) if s == "visible" => Ok(Some(Overflow::Visible)),
        Value::String(s) if s == "clip" => Ok(Some(Overflow::Clip)),
        Value::String(s) if s == "hidden" => Ok(Some(Overflow::Hidden)),
        Value::String(s) if s == "scroll" => Ok(Some(Overflow::Scroll)),
        _ => Err(Error::runtime(format!(
            "expected 'visible', 'clip', 'hidden' or 'scroll' for {key}"
        ))),
    }
}

fn layout(props: &Table) -> mlua::Result<Layout> {
    let flex = match props.raw_get::<Value>("flex")? {
        Value::Nil => None,
        Value::String(s) if s == "auto" => Some(Flex::Auto),
        Value::String(s) if s == "none" => Some(Flex::None),
        value => {
            let weight = finite(value, "flex")?;
            if weight <= 0. {
                return Err(Error::runtime("expected a positive flex weight"));
            }
            Some(Flex::Weight(weight))
        }
    };
    Ok(Layout {
        width: length(props, "width")?,
        height: length(props, "height")?,
        flex,
        overflow_x: overflow(props, "overflowX")?,
        overflow_y: overflow(props, "overflowY")?,
    })
}

fn fraction(props: &Table) -> mlua::Result<f32> {
    let value: f32 = props.raw_get("value")?;
    if !value.is_finite() {
        return Err(Error::runtime("expected a finite value"));
    }
    Ok(value.clamp(0., 1.))
}

fn samples(table: Table) -> mlua::Result<Arc<[f32]>> {
    let mut samples = Vec::with_capacity(table.raw_len());
    table.for_each(|key: Value, value: Value| {
        if key.as_usize() != Some(samples.len() + 1) {
            return Err(Error::runtime("expected a dense array of samples"));
        }
        samples.push(match value {
            Value::Integer(value) => value as f32,
            Value::Number(value) => value as f32,
            _ => return Err(Error::runtime("expected a numeric sample")),
        });
        Ok(())
    })?;
    Ok(samples.into())
}

fn plot_samples(table: Table) -> mlua::Result<PlotSamples<Arc<[f32]>>> {
    plot_slice(table, 1. / 64.)
}

fn plot_slice(table: Table, min_span: f32) -> mlua::Result<PlotSamples<Arc<[f32]>>> {
    let data = PlotSamples {
        values: samples(table.raw_get("values")?)?,
        first: table.raw_get("first")?,
        total: table.raw_get("total")?,
        start: table.raw_get("start")?,
        span: table.raw_get("span")?,
    };
    if data.total > u32::MAX as usize
        || data.first > data.total
        || data.values.len() > data.total - data.first
        || !(0.0..=1.0).contains(&data.start)
        || !(min_span..=1.0).contains(&data.span)
    {
        return Err(Error::runtime("expected a valid plot range"));
    }
    Ok(data)
}

fn color(props: &Table) -> mlua::Result<Rgba> {
    let value = props
        .raw_get::<Value>("color")?
        .as_usize()
        .filter(|&c| c <= 0xffffff)
        .ok_or_else(|| Error::runtime("expected a 24-bit RGB color"))?;
    Ok(rgb(value as u32))
}

fn timeline_bindings(lua: &Lua, ui: &Table) -> mlua::Result<()> {
    let visual = |read: fn(&Table) -> mlua::Result<Node>| {
        lua.create_function(move |lua, props: Table| {
            let node = read(&props)?;
            construct(lua, Some(props), |_| Ok(node))
        })
    };
    ui.set(
        "transportButton",
        lua.create_function(
            |lua, (glyph, primary, props): (UserDataRef<IconValue>, bool, Table)| {
                construct(lua, Some(props), |_| {
                    Ok(Node::TransportButton {
                        glyph: *glyph,
                        primary,
                    })
                })
            },
        )?,
    )?;
    ui.set(
        "inOutReadout",
        lua.create_function(|lua, (start, end, props): (String, String, Table)| {
            construct(lua, Some(props), |_| Ok(Node::InOutReadout(start, end)))
        })?,
    )?;
    ui.set(
        "timeScale",
        visual(|props| {
            let labels: Table = props.raw_get("labels")?;
            let mut values = Vec::new();
            labels.for_each(|key: Value, label: Value| {
                if key.as_usize() != Some(values.len() + 1) || values.len() == 256 {
                    return Err(Error::runtime("expected a dense array of up to 256 labels"));
                }
                let Value::String(label) = label else {
                    return Err(Error::runtime("expected a string label"));
                };
                values.push(label.to_str()?.to_owned());
                Ok(())
            })?;
            Ok(Node::TimeScale(values))
        })?,
    )?;
    ui.set(
        "trackGrid",
        lua.create_function(|lua, props: Table| {
            let divisions = props
                .raw_get::<Value>("divisions")?
                .as_usize()
                .filter(|n| (1..=256).contains(n))
                .ok_or_else(|| Error::runtime("expected 1 to 256 divisions"))?;
            let content: Option<f64> = props.raw_get("content")?;
            construct(lua, Some(props), |build| {
                Ok(Node::TrackGrid {
                    divisions,
                    content: content.map(|handle| build.index(handle)).transpose()?,
                })
            })
        })?,
    )?;
    ui.set(
        "playhead",
        visual(|props| {
            Ok(Node::Playhead {
                value: fraction(props)?,
                cap: props.raw_get("cap")?,
            })
        })?,
    )?;
    ui.set(
        "trackHeading",
        visual(|props| {
            Ok(Node::TrackHeading {
                text: props.raw_get("text")?,
                color: color(props)?,
                selected: props.raw_get("selected")?,
            })
        })?,
    )?;
    ui.set(
        "clipFace",
        lua.create_function(|lua, props: Table| {
            let fade = |key| match props.raw_get::<Value>(key)? {
                Value::Nil => Ok::<f32, Error>(0.),
                value => Ok(finite(value, key)?.clamp(0., 1.)),
            };
            let text = props.raw_get("text")?;
            let color = color(&props)?;
            let selected = props.raw_get("selected")?;
            let fades = [fade("fadeIn")?, fade("fadeOut")?];
            let preview: Option<f64> = props.raw_get("preview")?;
            construct(lua, Some(props), |build| {
                Ok(Node::ClipFace {
                    text,
                    color,
                    selected,
                    fades,
                    preview: preview.map(|handle| build.index(handle)).transpose()?,
                })
            })
        })?,
    )?;
    ui.set(
        "peakEnvelope",
        lua.create_function(|lua, (samples, props): (Table, Table)| {
            // A cropped preview can cover less than 1/64 of its source.
            let peaks = plot_slice(samples, f32::MIN_POSITIVE)?;
            let color = color(&props)?;
            construct(lua, Some(props), |_| {
                Ok(Node::PeakEnvelope { peaks, color })
            })
        })?,
    )?;
    ui.set(
        "keyCurve",
        visual(|props| {
            let points: Table = props.raw_get("points")?;
            let mut values = Vec::new();
            points.for_each(|key: Value, p: Table| {
                if key.as_usize() != Some(values.len() + 1) {
                    return Err(Error::runtime("expected a dense array of points"));
                }
                let x = finite(p.raw_get("x")?, "x")?;
                let y = finite(p.raw_get("y")?, "y")?;
                values.push(Point::new(x, y));
                Ok(())
            })?;
            Ok(Node::KeyCurve {
                points: values.into(),
                color: color(props)?,
            })
        })?,
    )?;
    ui.set(
        "rangeTrack",
        visual(|props| {
            let start = finite(props.raw_get("start")?, "start")?;
            let finish = finite(props.raw_get("finish")?, "finish")?;
            if !(0.0..=1.0).contains(&start) || !(start..=1.0).contains(&finish) {
                return Err(Error::runtime("expected 0 <= start <= finish <= 1"));
            }
            Ok(Node::RangeTrack { start, finish })
        })?,
    )?;
    Ok(())
}

pub fn bindings(lua: &Lua) -> mlua::Result<Table> {
    let ui = lua.create_table()?;
    timeline_bindings(lua, &ui)?;
    let text = |node: fn(String) -> Node| {
        lua.create_function(move |lua, (text, props): (String, Option<Table>)| {
            construct(lua, props, |_| Ok(node(text)))
        })
    };
    ui.set("text", text(Node::Text)?)?;
    ui.set("timeReadout", text(Node::TimeReadout)?)?;
    ui.set("title", text(Node::Title)?)?;
    ui.set("label", text(Node::Label)?)?;
    ui.set("axisLabel", text(Node::AxisLabel)?)?;
    ui.set("caption", text(Node::Caption)?)?;
    ui.set("navigationHeading", text(Node::NavigationHeading)?)?;
    let labeled = |node: fn(String, bool) -> Node| {
        lua.create_function(move |lua, (text, state, props): (String, Value, Table)| {
            let Value::Boolean(state) = state else {
                return Err(Error::runtime("expected a boolean control state"));
            };
            construct(lua, Some(props), |_| Ok(node(text, state)))
        })
    };
    ui.set("navigationItem", labeled(Node::NavigationItem)?)?;
    ui.set("branchHeader", labeled(Node::BranchHeader)?)?;
    ui.set("groupHeader", labeled(Node::GroupHeader)?)?;
    ui.set("controlTab", labeled(Node::ControlTab)?)?;
    ui.set("choiceTab", labeled(Node::ChoiceTab)?)?;
    ui.set("choiceSegment", labeled(Node::ChoiceSegment)?)?;
    ui.set(
        "controlStrip",
        lua.create_function(|lua, ()| construct(lua, None, |_| Ok(Node::ControlStrip)))?,
    )?;
    ui.set(
        "footerGrip",
        lua.create_function(|lua, props: Table| {
            construct(lua, Some(props), |_| Ok(Node::FooterGrip))
        })?,
    )?;
    ui.set(
        "scrollThumb",
        lua.create_function(|lua, (axis, dragging, props): (String, bool, Table)| {
            let axis = match axis.as_str() {
                "horizontal" => Axis::Horizontal,
                "vertical" => Axis::Vertical,
                _ => {
                    return Err(Error::runtime(
                        "expected a horizontal or vertical scroll thumb",
                    ));
                }
            };
            construct(lua, Some(props), |_| {
                Ok(Node::ScrollThumb { axis, dragging })
            })
        })?,
    )?;
    ui.set("navigationMessage", text(Node::NavigationMessage)?)?;
    ui.set("navigationStatus", text(Node::NavigationStatus)?)?;
    let chart = |node: fn(Arc<[f32]>) -> Node| {
        lua.create_function(move |lua, (values, props): (Table, Option<Table>)| {
            construct(lua, props, |_| Ok(node(samples(values)?)))
        })
    };
    ui.set("sparkbars", chart(Node::Sparkbars)?)?;
    ui.set("sparkline", chart(Node::Sparkline)?)?;
    ui.set(
        "scopeTrace",
        lua.create_function(|lua, (data, props): (Table, Table)| {
            construct(lua, Some(props), |_| Ok(Node::Scope(plot_samples(data)?)))
        })?,
    )?;
    ui.set(
        "spectrumBars",
        lua.create_function(|lua, (channels, props): (Table, Table)| {
            let mut layers = Vec::new();
            channels.for_each(|key: Value, channel: Table| {
                if key.as_usize() != Some(layers.len() + 1) {
                    return Err(Error::runtime("expected a dense array of channels"));
                }
                layers.push((plot_samples(channel.raw_get("samples")?)?, color(&channel)?));
                Ok(())
            })?;
            construct(lua, Some(props), |_| Ok(Node::Spectrum(layers)))
        })?,
    )?;
    ui.set(
        "waveformBars",
        lua.create_function(|lua, (values, playhead, props): (Table, f32, Table)| {
            if !playhead.is_finite() {
                return Err(Error::runtime("expected a finite playhead"));
            }
            construct(lua, Some(props), |_| {
                Ok(Node::Waveform {
                    peaks: plot_samples(values)?,
                    playhead,
                })
            })
        })?,
    )?;
    ui.set(
        "seekTrack",
        lua.create_function(|lua, props: Table| {
            let value = fraction(&props)?;
            construct(lua, Some(props), |_| Ok(Node::SeekTrack(value)))
        })?,
    )?;
    ui.set(
        "icon",
        lua.create_function(
            |lua, (glyph, size, props): (UserDataRef<IconValue>, Option<f32>, Option<Table>)| {
                if size.is_some_and(|s| !s.is_finite() || s <= 0.) {
                    return Err(Error::runtime("expected a positive finite icon size"));
                }
                if let Some(layout) = &props
                    && !layout.raw_get::<Value>("id")?.is_nil()
                {
                    return Err(Error::runtime("ui.icon accepts layout properties only"));
                }
                construct(lua, props, |_| {
                    Ok(Node::Icon {
                        glyph: *glyph,
                        size,
                    })
                })
            },
        )?,
    )?;
    ui.set(
        "sigil",
        lua.create_function(|lua, (size, props): (f32, Option<Table>)| {
            if !size.is_finite() || size <= 0. {
                return Err(Error::runtime("expected a positive finite sigil size"));
            }
            construct(lua, props, |_| Ok(Node::Sigil(size)))
        })?,
    )?;
    ui.set(
        "elapsedTime",
        lua.create_function(|lua, (seconds, props): (f32, Option<Table>)| {
            if !seconds.is_finite() {
                return Err(Error::runtime("expected finite seconds"));
            }
            construct(lua, props, |_| Ok(Node::ElapsedTime(seconds)))
        })?,
    )?;
    ui.set(
        "mediaPlaceholder",
        lua.create_function(|lua, props: Table| {
            let status = match props.raw_get::<String>("status")?.as_str() {
                "empty" => MediaStatus::Empty,
                "loading" => MediaStatus::Loading,
                "error" => MediaStatus::Error,
                _ => {
                    return Err(Error::runtime(
                        "expected media status 'empty', 'loading' or 'error'",
                    ));
                }
            };
            let text = props.raw_get("text")?;
            construct(lua, Some(props), |_| {
                Ok(Node::MediaPlaceholder { status, text })
            })
        })?,
    )?;
    ui.set(
        "rule",
        lua.create_function(|lua, props: Option<Table>| construct(lua, props, |_| Ok(Node::Rule)))?,
    )?;
    ui.set(
        "progress",
        lua.create_function(|lua, props: Table| {
            let value = fraction(&props)?;
            construct(lua, Some(props), |_| Ok(Node::Progress(value)))
        })?,
    )?;
    ui.set(
        "levelMeter",
        lua.create_function(|lua, props: Table| {
            let value = fraction(&props)?;
            let peak: Option<f32> = props.raw_get("peak")?;
            if peak.is_some_and(|p| !p.is_finite()) {
                return Err(Error::runtime("expected a finite peak"));
            }
            let peak = peak.map(|p| p.clamp(0., 1.));
            let readout = props.raw_get("readout")?;
            construct(lua, Some(props), |_| {
                Ok(Node::LevelMeter {
                    value,
                    peak,
                    readout,
                })
            })
        })?,
    )?;
    ui.set(
        "button",
        lua.create_function(|lua, props: Table| {
            let text = props.raw_get("text")?;
            construct(lua, Some(props), |_| Ok(Node::Button { text }))
        })?,
    )?;
    ui.set(
        "dial",
        lua.create_function(|lua, props: Table| {
            let value = fraction(&props)?;
            let diameter: Option<f32> = props.raw_get("diameter")?;
            if diameter.is_some_and(|d| !d.is_finite() || d <= 0.) {
                return Err(Error::runtime("expected a positive finite dial diameter"));
            }
            construct(lua, Some(props), |_| Ok(Node::Dial { value, diameter }))
        })?,
    )?;
    ui.set(
        "labeledDial",
        lua.create_function(|lua, props: Table| {
            let value = fraction(&props)?;
            let label = props.raw_get("label")?;
            let readout = props.raw_get("readout")?;
            construct(lua, Some(props), |_| {
                Ok(Node::LabeledDial {
                    label,
                    value,
                    readout,
                })
            })
        })?,
    )?;
    ui.set(
        "sliderTrack",
        lua.create_function(|lua, props: Table| {
            let value = fraction(&props)?;
            let readout = props.raw_get("readout")?;
            construct(lua, Some(props), |_| {
                Ok(Node::SliderTrack { value, readout })
            })
        })?,
    )?;
    let container = |node: fn(Vec<usize>) -> Node| {
        lua.create_function(move |lua, (children, props): (Table, Option<Table>)| {
            construct(lua, props, |build| {
                Ok(node(build.children(children, |h| build.index(h))?))
            })
        })
    };
    ui.set("row", container(Node::Row)?)?;
    ui.set("column", container(Node::Column)?)?;
    ui.set("footerPanel", container(Node::FooterPanel)?)?;
    ui.set(
        "scrollHandle",
        lua.create_function(|_, ()| Ok(ScrollHandle::default()))?,
    )?;
    ui.set(
        "stack",
        lua.create_function(|lua, (children, props): (Table, Option<Table>)| {
            construct(lua, props, |build| {
                Ok(Node::Stack(
                    build.children(children, |child| build.layer(child))?,
                ))
            })
        })?,
    )?;
    ui.set(
        "grid",
        lua.create_function(|lua, props: Table| {
            let columns = columns(props.raw_get("columns")?)?;
            let children = props.raw_get("children")?;
            construct(lua, Some(props), |build| {
                Ok(Node::Grid {
                    columns,
                    children: build.children(children, |h| build.index(h))?,
                })
            })
        })?,
    )?;
    ui.set(
        "notify",
        lua.create_function(|lua, ()| {
            if let Some(mut active) = lua
                .app_data_mut::<Active<Callback>>()
                .filter(|active| active.thread == lua.current_thread())
            {
                active.state.notified = true;
            }
            Ok(())
        })?,
    )?;
    Ok(ui)
}

enum RenderState {
    Idle,
    InFlight,
    InFlightDirty,
}

struct LiveView {
    render: RenderState,
    dispose: Option<Function>,
    view: Table,
    connection: ViewConnection,
    mounts: Mounts,
}

impl LiveView {
    async fn dispose(self, instance: &mut Instance) -> Result<()> {
        if let Some(dispose) = self.dispose {
            instance
                .call::<()>(dispose, ())
                .await
                .context("disposing view")?;
        }
        Ok(())
    }
}

/// One collection per instance. Drive attach and dispatch serially on its worker.
#[derive(Default)]
pub struct Views {
    live: HashMap<EntityId, LiveView>,
    build_id: BuildId,
}

impl Views {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn attach(
        &mut self,
        instance: &mut Instance,
        view: Table,
        connection: ViewConnection,
    ) -> Result<()> {
        let mut live = LiveView {
            render: RenderState::Idle,
            dispose: view.raw_get("dispose")?,
            view,
            connection,
            mounts: Mounts::default(),
        };
        if let Err(error) = rebuild(instance, &mut live, &mut self.build_id).await {
            if let Err(cleanup) = live.dispose(instance).await {
                return Err(error.context(format!("cleanup also failed: {cleanup:#}")));
            }
            return Err(error);
        }
        self.live.insert(live.connection.id, live);
        Ok(())
    }

    /// Request a rebuild of one mount. Closed mounts ignore late notifications.
    pub async fn notify(&mut self, instance: &mut Instance, id: EntityId) -> Result<()> {
        if let Some(live) = self.live.get_mut(&id) {
            rebuild(instance, live, &mut self.build_id).await?;
        }
        Ok(())
    }

    pub async fn dispatch(
        &mut self,
        instance: &mut Instance,
        Event(id, action): Event,
    ) -> Result<()> {
        let Some(live) = self.live.get_mut(&id) else {
            return Ok(());
        };
        let (state, ()) = match action {
            Action::Rendered => {
                let previous = std::mem::replace(&mut live.render, RenderState::Idle);
                if matches!(previous, RenderState::InFlightDirty) {
                    rebuild(instance, live, &mut self.build_id).await?;
                }
                return Ok(());
            }
            Action::Close => {
                if let Some(live) = self.live.remove(&id) {
                    live.dispose(instance).await?;
                }
                return Ok(());
            }
            Action::Click(target) => {
                let Some(handler) = live.mounts.click(&target) else {
                    return Ok(());
                };
                let args = (target.key.as_ref(), handler.target);
                invoke(instance, handler.function, Callback::default(), args).await?
            }
            Action::Drag(target, event) => {
                let Some((handler, gesture)) = live.mounts.drag(&target, event.phase)? else {
                    return Ok(());
                };
                let drag = LuaDrag {
                    gesture,
                    id: target.key.as_ref(),
                    target: handler.target,
                    event,
                };
                invoke(instance, handler.function, Callback::default(), drag).await?
            }
            Action::Measured(target, since, event) => {
                let Some(handler) = live.mounts.measure(&target, since) else {
                    return Ok(());
                };
                let measured = LuaMeasurement {
                    id: target.key.as_ref(),
                    target: handler.target,
                    event,
                };
                invoke(instance, handler.function, Callback::default(), measured).await?
            }
            Action::Wheel(target, event) => {
                let Some(handler) = live.mounts.wheel(&target) else {
                    return Ok(());
                };
                let wheel = LuaWheel {
                    id: target.key.as_ref(),
                    target: handler.target,
                    event,
                };
                invoke(instance, handler.function, Callback::default(), wheel).await?
            }
        };
        if state.notified {
            rebuild(instance, live, &mut self.build_id).await?;
        }
        Ok(())
    }
}

async fn rebuild(instance: &mut Instance, live: &mut LiveView, id: &mut BuildId) -> Result<()> {
    // Only an idle view may publish. All changes during a pending render
    // collapse into one build of the latest state when GPUI consumes it.
    if !matches!(live.render, RenderState::Idle) {
        live.render = RenderState::InFlightDirty;
        return Ok(());
    }
    id.0 = id.0.checked_add(1).context("UI build IDs exhausted")?;
    let build = Build {
        id: *id,
        nodes: Vec::new(),
        layouts: HashMap::new(),
        bindings: Vec::new(),
        scroll_handles: Vec::new(),
    };
    let (build, handle) = invoke(instance, live.view.raw_get("build")?, build, ()).await?;
    let lua = live
        .view
        .weak_lua()
        .try_upgrade()
        .context("view VM was dropped")?;
    build.publish(&lua, handle, live)
}

fn point(lua: &Lua, p: Point<f32>) -> mlua::Result<Table> {
    let data = lua.create_table()?;
    data.set("x", p.x)?;
    data.set("y", p.y)?;
    Ok(data)
}

fn event_table(lua: &Lua, id: &str, current_target: AnyUserData) -> mlua::Result<Table> {
    let data = lua.create_table()?;
    data.set("id", id)?;
    data.set("currentTarget", current_target)?;
    Ok(data)
}

struct LuaMeasurement<'a> {
    id: &'a str,
    target: AnyUserData,
    event: Measurement,
}

impl IntoLua for LuaMeasurement<'_> {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let data = event_table(lua, self.id, self.target)?;
        let geometry = lua.create_table()?;
        let (field, size) = match self.event {
            Measurement::Size(size) => ("size", size),
            Measurement::Bounds(bounds) => {
                geometry.set("x", f32::from(bounds.origin.x))?;
                geometry.set("y", f32::from(bounds.origin.y))?;
                ("bounds", bounds.size)
            }
        };
        geometry.set("width", f32::from(size.width))?;
        geometry.set("height", f32::from(size.height))?;
        geometry.set_readonly(true);
        data.set(field, geometry)?;
        Ok(Value::Table(data))
    }
}

fn pointer_event(
    lua: &Lua,
    id: &str,
    target: AnyUserData,
    position: Point<Pixels>,
    modifiers: Modifiers,
) -> mlua::Result<Table> {
    let data = event_table(lua, id, target)?;
    data.set("position", point(lua, position.map(f32::from))?)?;
    let keys = lua.create_table()?;
    keys.set("shift", modifiers.shift)?;
    keys.set("control", modifiers.control)?;
    keys.set("alt", modifiers.alt)?;
    keys.set("platform", modifiers.platform)?;
    keys.set("function", modifiers.function)?;
    data.set("modifiers", keys)?;
    Ok(data)
}

struct LuaDrag<'a> {
    gesture: AnyUserData,
    id: &'a str,
    target: AnyUserData,
    event: DragEvent,
}

impl IntoLua for LuaDrag<'_> {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let event = self.event;
        let data = pointer_event(lua, self.id, self.target, event.position, event.modifiers)?;
        data.set("gesture", self.gesture)?;
        data.set("origin", point(lua, event.origin.map(f32::from))?)?;
        data.set(
            "phase",
            match event.phase {
                DragPhase::Start => "start",
                DragPhase::Update => "update",
                DragPhase::End => "end",
                DragPhase::Cancel => "cancel",
            },
        )?;
        Ok(Value::Table(data))
    }
}

struct LuaWheel<'a> {
    id: &'a str,
    target: AnyUserData,
    event: ScrollEvent,
}

impl IntoLua for LuaWheel<'_> {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let event = self.event;
        let data = pointer_event(lua, self.id, self.target, event.position, event.modifiers)?;
        let (unit, delta) = match event.delta {
            ScrollDelta::Pixels(p) => ("pixels", point(lua, p.map(f32::from))?),
            ScrollDelta::Lines(p) => ("lines", point(lua, p)?),
        };
        delta.set("unit", unit)?;
        data.set("delta", delta)?;
        data.set(
            "touchPhase",
            match event.touch_phase {
                TouchPhase::Started => "started",
                TouchPhase::Moved => "moved",
                TouchPhase::Ended => "ended",
                TouchPhase::Cancelled => "cancelled",
            },
        )?;
        data.set(
            "source",
            match event.source {
                ScrollSource::Pointer => "pointer",
                ScrollSource::Touch => "touch",
            },
        )?;
        Ok(Value::Table(data))
    }
}
