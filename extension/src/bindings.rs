use lightforest_runtime::Library;
use lightforest_runtime::mlua::{self, Lua, Table};

pub fn library() -> Library {
    lightforest_luau_ui::library().native("app", app)
}

fn app(lua: &Lua) -> mlua::Result<Table> {
    lua.create_table()
}
