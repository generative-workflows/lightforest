use lightforest_runtime::mlua::{self, Lua, Table};
use lightforest_ui::icons::{Icon, Lightforest, Tabler};

/// Only the static artwork crosses from the Luau VM to the view.
#[derive(Clone, Copy)]
pub struct IconValue(&'static str);

impl Icon for IconValue {
    fn svg(&self) -> &'static str {
        self.0
    }
}

pub fn bindings(lua: &Lua) -> mlua::Result<Table> {
    let icons = lua.create_table()?;
    icons.set("tabler", icon_set(lua, Tabler::ALL)?)?;
    icons.set("lightforest", icon_set(lua, Lightforest::ALL)?)?;
    Ok(icons)
}

fn icon_set(lua: &Lua, entries: &[(&str, impl Icon)]) -> mlua::Result<Table> {
    let set = lua.create_table_with_capacity(0, entries.len())?;
    for (name, glyph) in entries {
        set.set(*name, lua.create_any_userdata(IconValue(glyph.svg()))?)?;
    }
    set.set_readonly(true);
    Ok(set)
}
