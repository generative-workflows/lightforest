use std::collections::{HashMap, HashSet};

use gpui::EntityId;
use lightforest_luau_ui::IconValue;
use lightforest_runtime::mlua::{
    self, Error, Function, Lua, Table, UserData, UserDataMethods, UserDataRef,
};
use tokio::sync::mpsc;

/// The transferable part of a registration. Factories stay on the worker.
pub struct ViewInfo {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub icon: Option<IconValue>,
}

#[derive(Default)]
pub struct Registrations {
    pub views: Vec<ViewInfo>,
    pub factories: HashMap<String, Function>,
}

pub struct Notifications {
    open: HashMap<EntityId, String>,
    mounts: HashMap<String, HashSet<EntityId>>,
    dirty: HashSet<EntityId>,
    wake: mpsc::Sender<()>,
}

impl Notifications {
    pub fn new(wake: mpsc::Sender<()>) -> Self {
        Self {
            open: HashMap::new(),
            mounts: HashMap::new(),
            dirty: HashSet::new(),
            wake,
        }
    }

    pub fn attach(lua: &Lua, name: &str, id: EntityId) {
        let mut pending = lua.app_data_mut::<Self>().expect("installed before init");
        pending.open.insert(id, name.to_owned());
        pending
            .mounts
            .entry(name.to_owned())
            .or_default()
            .insert(id);
    }

    pub fn close(lua: &Lua, id: EntityId) {
        let mut pending = lua.app_data_mut::<Self>().expect("installed before init");
        pending.dirty.remove(&id);
        if let Some(name) = pending.open.remove(&id)
            && let Some(mounts) = pending.mounts.get_mut(&name)
        {
            mounts.remove(&id);
        }
    }

    pub fn take(lua: &Lua) -> HashSet<EntityId> {
        let mut pending = lua.app_data_mut::<Self>().expect("installed before init");
        std::mem::take(&mut pending.dirty)
    }
}

// A generational ID never owns the GPUI entity or its Luau view.
pub struct ViewHandle(pub EntityId);

impl UserData for ViewHandle {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("notify", |lua, view, ()| {
            let mut pending = lua
                .app_data_mut::<Notifications>()
                .expect("installed before init");
            if pending.open.contains_key(&view.0) && pending.dirty.insert(view.0) {
                let _ = pending.wake.try_send(());
            }
            Ok(())
        });
    }
}

struct RegisteredView(String);

impl UserData for RegisteredView {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("notify", |lua, view, ()| {
            let mut pending = lua
                .app_data_mut::<Notifications>()
                .expect("installed before init");
            let Notifications {
                mounts,
                dirty,
                wake,
                ..
            } = &mut *pending;
            if let Some(ids) = mounts.get(&view.0) {
                dirty.extend(ids);
                if !ids.is_empty() {
                    let _ = wake.try_send(());
                }
            }
            Ok(())
        });
    }
}

fn register(lua: &Lua, spec: Table) -> mlua::Result<RegisteredView> {
    let info = ViewInfo {
        id: spec.raw_get("id")?,
        name: spec.raw_get("name")?,
        description: spec.raw_get("description")?,
        icon: spec
            .raw_get::<Option<UserDataRef<IconValue>>>("icon")?
            .map(|icon| *icon),
    };
    if info.id.trim().is_empty() || info.name.trim().is_empty() {
        return Err(Error::runtime("view id and name must be nonempty"));
    }
    let create = spec.raw_get::<Function>("create")?;
    let mut registrations = lua
        .app_data_mut::<Registrations>()
        .ok_or_else(|| Error::runtime("registerView is only available during init"))?;
    if registrations.factories.contains_key(&info.id) {
        return Err(Error::runtime(format!("duplicate view id: {}", info.id)));
    }
    let handle = RegisteredView(info.id.clone());
    registrations.factories.insert(info.id.clone(), create);
    registrations.views.push(info);
    Ok(handle)
}

pub fn bindings(lua: &Lua) -> mlua::Result<Table> {
    let native = lua.create_table()?;
    native.set("registerView", lua.create_function(register)?)?;
    Ok(native)
}
