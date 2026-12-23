//! Native constructors decode each visual's vocabulary. The VM owns the build.
use std::sync::Arc;

use gpui::{Axis, Point, Rgba, px, rgb};
use lightforest_runtime::Library;
use lightforest_runtime::mlua::{self, Error, Function, Lua, Table, UserDataRef, Value};
use lightforest_ui::components::{MediaStatus, PlotSamples};
use lightforest_ui::layout::Columns;

use crate::icons::{self, IconValue};
use crate::tree::{Node, NodeIndex, Visual};
use crate::vm::{self, element};
use crate::{finite, graphics};

/// Register under a host-chosen namespace. Scripts import @namespace/ui and its families.
pub fn library() -> Library {
    Library::new()
        .source("icons", include_str!("../luau/icons.luau"))
        .source("ui", include_str!("../luau/ui/init.luau"))
        .source("ui/controls", include_str!("../luau/ui/controls.luau"))
        .source("ui/navigation", include_str!("../luau/ui/navigation.luau"))
        .source("ui/scroll", include_str!("../luau/ui/scroll.luau"))
        .source("ui/plots", include_str!("../luau/ui/plots.luau"))
        .source("ui/timeline", include_str!("../luau/ui/timeline/init.luau"))
        .source(
            "ui/timeline/clip",
            include_str!("../luau/ui/timeline/clip.luau"),
        )
        .source(
            "ui/timeline/keys",
            include_str!("../luau/ui/timeline/keys.luau"),
        )
        .source(
            "ui/timeline/playback",
            include_str!("../luau/ui/timeline/playback.luau"),
        )
        .source(
            "ui/internal/value",
            include_str!("../luau/ui/internal/value.luau"),
        )
        .source(
            "ui/internal/viewport",
            include_str!("../luau/ui/internal/viewport.luau"),
        )
        .source(
            "ui/internal/samples",
            include_str!("../luau/ui/internal/samples.luau"),
        )
        .source(
            "ui/internal/tabs",
            include_str!("../luau/ui/internal/tabs.luau"),
        )
        .native("icons", icons::bindings)
        .native("ui", ui)
        .native("ui/controls", controls)
        .native("ui/navigation", navigation)
        .native("ui/scroll", scroll)
        .native("ui/plots", plots)
        .native("ui/timeline", timeline)
        .initialize(vm::initialize)
}

fn text(lua: &Lua, node: fn(String) -> Visual) -> mlua::Result<Function> {
    element(lua, move |_, (text, props)| {
        Ok((Node::Leaf(node(text)), props))
    })
}

fn labeled(lua: &Lua, node: fn(String, bool) -> Visual) -> mlua::Result<Function> {
    element(lua, move |_, (text, state, props)| {
        let Value::Boolean(state) = state else {
            return Err(Error::runtime("expected a boolean control state"));
        };
        Ok((Node::Leaf(node(text, state)), Some(props)))
    })
}

fn visual(
    lua: &Lua,
    read: impl Fn(&Table) -> mlua::Result<Visual> + 'static,
) -> mlua::Result<Function> {
    element(lua, move |_, props| {
        Ok((Node::Leaf(read(&props)?), Some(props)))
    })
}

fn container(lua: &Lua, node: fn(Vec<NodeIndex>) -> Node) -> mlua::Result<Function> {
    element(lua, move |build, (children, props)| {
        Ok((node(build.children(children)?), props))
    })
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
    let count = value
        .as_usize()
        .filter(|n| (1..=usize::from(u16::MAX)).contains(n))
        .ok_or_else(|| {
            Error::runtime("expected a positive column count or ui.autoFit(minWidth)")
        })?;
    Ok(Columns::Fixed(count as u16))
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

fn ui(lua: &Lua) -> mlua::Result<Table> {
    let ui = lua.create_table()?;
    graphics::register(lua, &ui)?;
    ui.set("text", text(lua, Visual::Text)?)?;
    ui.set("title", text(lua, Visual::Title)?)?;
    ui.set("label", text(lua, Visual::Label)?)?;
    ui.set("caption", text(lua, Visual::Caption)?)?;
    ui.set(
        "icon",
        element(
            lua,
            |_, (glyph, size, props): (UserDataRef<IconValue>, Option<f32>, Option<Table>)| {
                if size.is_some_and(|s| !s.is_finite() || s <= 0.) {
                    return Err(Error::runtime("expected a positive finite icon size"));
                }
                if let Some(layout) = &props
                    && !layout.raw_get::<Value>("id")?.is_nil()
                {
                    return Err(Error::runtime("ui.icon accepts layout properties only"));
                }
                Ok((
                    Node::Leaf(Visual::Icon {
                        glyph: *glyph,
                        size,
                    }),
                    props,
                ))
            },
        )?,
    )?;
    ui.set(
        "sigil",
        element(lua, |_, (size, props): (f32, Option<Table>)| {
            if !size.is_finite() || size <= 0. {
                return Err(Error::runtime("expected a positive finite sigil size"));
            }
            Ok((Node::Leaf(Visual::Sigil(size)), props))
        })?,
    )?;
    ui.set(
        "elapsedTime",
        element(lua, |_, (seconds, props): (f32, Option<Table>)| {
            if !seconds.is_finite() {
                return Err(Error::runtime("expected finite seconds"));
            }
            Ok((Node::Leaf(Visual::ElapsedTime(seconds)), props))
        })?,
    )?;
    ui.set(
        "mediaPlaceholder",
        visual(lua, |props| {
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
            Ok(Visual::MediaPlaceholder { status, text })
        })?,
    )?;
    ui.set(
        "rule",
        element(lua, |_, props| Ok((Node::Leaf(Visual::Rule), props)))?,
    )?;
    ui.set(
        "progress",
        visual(lua, |props| Ok(Visual::Progress(fraction(props)?)))?,
    )?;
    ui.set(
        "levelMeter",
        visual(lua, |props| {
            let value = fraction(props)?;
            let peak: Option<f32> = props.raw_get("peak")?;
            if peak.is_some_and(|p| !p.is_finite()) {
                return Err(Error::runtime("expected a finite peak"));
            }
            Ok(Visual::LevelMeter {
                value,
                peak: peak.map(|p| p.clamp(0., 1.)),
                readout: props.raw_get("readout")?,
            })
        })?,
    )?;
    ui.set(
        "button",
        visual(lua, |props| {
            Ok(Visual::Button {
                text: props.raw_get("text")?,
            })
        })?,
    )?;
    ui.set("row", container(lua, Node::Row)?)?;
    ui.set("column", container(lua, Node::Column)?)?;
    ui.set("scrollHandle", lua.create_function(vm::scroll_handle)?)?;
    ui.set(
        "stack",
        element(lua, |build, (children, props)| {
            Ok((Node::Stack(build.layers(children)?), props))
        })?,
    )?;
    ui.set(
        "grid",
        element(lua, |build, props: Table| {
            let columns = columns(props.raw_get("columns")?)?;
            let children = build.children(props.raw_get("children")?)?;
            Ok((Node::Grid { columns, children }, Some(props)))
        })?,
    )?;
    ui.set("notify", lua.create_function(vm::notify)?)?;
    Ok(ui)
}

fn controls(lua: &Lua) -> mlua::Result<Table> {
    let ui = lua.create_table()?;
    ui.set(
        "dial",
        visual(lua, |props| {
            let value = fraction(props)?;
            let diameter: Option<f32> = props.raw_get("diameter")?;
            if diameter.is_some_and(|d| !d.is_finite() || d <= 0.) {
                return Err(Error::runtime("expected a positive finite dial diameter"));
            }
            Ok(Visual::Dial { value, diameter })
        })?,
    )?;
    ui.set(
        "labeledDial",
        visual(lua, |props| {
            Ok(Visual::LabeledDial {
                value: fraction(props)?,
                label: props.raw_get("label")?,
                readout: props.raw_get("readout")?,
            })
        })?,
    )?;
    ui.set(
        "sliderTrack",
        visual(lua, |props| {
            Ok(Visual::SliderTrack {
                value: fraction(props)?,
                readout: props.raw_get("readout")?,
            })
        })?,
    )?;
    Ok(ui)
}

fn navigation(lua: &Lua) -> mlua::Result<Table> {
    let ui = lua.create_table()?;
    ui.set("navigationHeading", text(lua, Visual::NavigationHeading)?)?;
    ui.set("navigationItem", labeled(lua, Visual::NavigationItem)?)?;
    ui.set("branchHeader", labeled(lua, Visual::BranchHeader)?)?;
    ui.set("groupHeader", labeled(lua, Visual::GroupHeader)?)?;
    ui.set("controlTab", labeled(lua, Visual::ControlTab)?)?;
    ui.set("choiceTab", labeled(lua, Visual::ChoiceTab)?)?;
    ui.set(
        "controlStrip",
        element(lua, |_, ()| Ok((Node::Leaf(Visual::ControlStrip), None)))?,
    )?;
    ui.set("footerGrip", visual(lua, |_| Ok(Visual::FooterGrip))?)?;
    ui.set("navigationMessage", text(lua, Visual::NavigationMessage)?)?;
    ui.set("navigationStatus", text(lua, Visual::NavigationStatus)?)?;
    ui.set("footerPanel", container(lua, Node::FooterPanel)?)?;
    Ok(ui)
}

fn scroll(lua: &Lua) -> mlua::Result<Table> {
    let ui = lua.create_table()?;
    ui.set(
        "scrollThumb",
        element(lua, |_, (axis, dragging, props): (String, bool, Table)| {
            let axis = match axis.as_str() {
                "horizontal" => Axis::Horizontal,
                "vertical" => Axis::Vertical,
                _ => {
                    return Err(Error::runtime(
                        "expected a horizontal or vertical scroll thumb",
                    ));
                }
            };
            Ok((
                Node::Leaf(Visual::ScrollThumb { axis, dragging }),
                Some(props),
            ))
        })?,
    )?;
    Ok(ui)
}

fn plots(lua: &Lua) -> mlua::Result<Table> {
    let ui = lua.create_table()?;
    ui.set("axisLabel", text(lua, Visual::AxisLabel)?)?;
    let chart = |node: fn(Arc<[f32]>) -> Visual| {
        element(lua, move |_, (values, props)| {
            Ok((Node::Leaf(node(samples(values)?)), props))
        })
    };
    ui.set("sparkbars", chart(Visual::Sparkbars)?)?;
    ui.set("sparkline", chart(Visual::Sparkline)?)?;
    ui.set(
        "scopeTrace",
        element(lua, |_, (data, props)| {
            Ok((Node::Leaf(Visual::Scope(plot_samples(data)?)), Some(props)))
        })?,
    )?;
    ui.set(
        "spectrumBars",
        element(lua, |_, (channels, props): (Table, Table)| {
            let mut layers = Vec::new();
            channels.for_each(|key: Value, channel: Table| {
                if key.as_usize() != Some(layers.len() + 1) {
                    return Err(Error::runtime("expected a dense array of channels"));
                }
                layers.push((plot_samples(channel.raw_get("samples")?)?, color(&channel)?));
                Ok(())
            })?;
            Ok((Node::Leaf(Visual::Spectrum(layers)), Some(props)))
        })?,
    )?;
    ui.set(
        "waveformBars",
        element(lua, |_, (values, playhead, props): (Table, f32, Table)| {
            if !playhead.is_finite() {
                return Err(Error::runtime("expected a finite playhead"));
            }
            let peaks = plot_samples(values)?;
            Ok((
                Node::Leaf(Visual::Waveform { peaks, playhead }),
                Some(props),
            ))
        })?,
    )?;
    ui.set(
        "seekTrack",
        visual(lua, |props| Ok(Visual::SeekTrack(fraction(props)?)))?,
    )?;
    Ok(ui)
}

fn timeline(lua: &Lua) -> mlua::Result<Table> {
    let ui = lua.create_table()?;
    ui.set("timeReadout", text(lua, Visual::TimeReadout)?)?;
    ui.set("choiceTab", labeled(lua, Visual::ChoiceTab)?)?;
    ui.set("choiceSegment", labeled(lua, Visual::ChoiceSegment)?)?;
    ui.set(
        "transportButton",
        element(
            lua,
            |_, (glyph, primary, props): (UserDataRef<IconValue>, bool, Table)| {
                Ok((
                    Node::Leaf(Visual::TransportButton {
                        glyph: *glyph,
                        primary,
                    }),
                    Some(props),
                ))
            },
        )?,
    )?;
    ui.set(
        "inOutReadout",
        element(lua, |_, (start, end, props)| {
            Ok((Node::Leaf(Visual::InOutReadout(start, end)), Some(props)))
        })?,
    )?;
    ui.set(
        "timeScale",
        visual(lua, |props| {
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
            Ok(Visual::TimeScale(values))
        })?,
    )?;
    ui.set(
        "trackGrid",
        element(lua, |build, props: Table| {
            let divisions = props
                .raw_get::<Value>("divisions")?
                .as_usize()
                .filter(|n| (1..=256).contains(n))
                .ok_or_else(|| Error::runtime("expected 1 to 256 divisions"))?;
            let content = props
                .raw_get::<Option<f64>>("content")?
                .map(|handle| build.index(handle))
                .transpose()?;
            Ok((Node::TrackGrid { divisions, content }, Some(props)))
        })?,
    )?;
    ui.set(
        "playhead",
        visual(lua, |props| {
            Ok(Visual::Playhead {
                value: fraction(props)?,
                cap: props.raw_get("cap")?,
            })
        })?,
    )?;
    ui.set(
        "trackHeading",
        visual(lua, |props| {
            Ok(Visual::TrackHeading {
                text: props.raw_get("text")?,
                color: color(props)?,
                selected: props.raw_get("selected")?,
            })
        })?,
    )?;
    ui.set(
        "clipFace",
        element(lua, |build, props: Table| {
            let fade = |key| match props.raw_get::<Value>(key)? {
                Value::Nil => Ok::<f32, Error>(0.),
                value => Ok(finite(value, key)?.clamp(0., 1.)),
            };
            let node = Node::ClipFace {
                text: props.raw_get("text")?,
                color: color(&props)?,
                selected: props.raw_get("selected")?,
                fades: [fade("fadeIn")?, fade("fadeOut")?],
                preview: props
                    .raw_get::<Option<f64>>("preview")?
                    .map(|handle| build.index(handle))
                    .transpose()?,
            };
            Ok((node, Some(props)))
        })?,
    )?;
    ui.set(
        "peakEnvelope",
        element(lua, |_, (samples, props)| {
            // A cropped preview can cover less than 1/64 of its source.
            let peaks = plot_slice(samples, f32::MIN_POSITIVE)?;
            let color = color(&props)?;
            Ok((
                Node::Leaf(Visual::PeakEnvelope { peaks, color }),
                Some(props),
            ))
        })?,
    )?;
    ui.set(
        "keyCurve",
        visual(lua, |props| {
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
            Ok(Visual::KeyCurve {
                points: values.into(),
                color: color(props)?,
            })
        })?,
    )?;
    ui.set(
        "rangeTrack",
        visual(lua, |props| {
            let start = finite(props.raw_get("start")?, "start")?;
            let finish = finite(props.raw_get("finish")?, "finish")?;
            if !(0.0..=1.0).contains(&start) || !(start..=1.0).contains(&finish) {
                return Err(Error::runtime("expected 0 <= start <= finish <= 1"));
            }
            Ok(Visual::RangeTrack { start, finish })
        })?,
    )?;
    Ok(ui)
}
