use lightforest_media_luau::Image;
use lightforest_runtime::mlua::{
    AnyUserData, Error, Lua, MetaMethod, Result, Table, UserData, UserDataFields, UserDataMethods,
    UserDataRef,
};
use lightforest_ui::graphics::{self, ImageSource};

use crate::tree::{Node, Visual};
use crate::vm::element;

struct Surface(graphics::Surface);

impl UserData for Surface {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "Surface");
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("present", |_, surface, image: UserDataRef<Image>| {
            surface.0.present(image.0.clone());
            Ok(())
        });
        methods.add_method("current", |_, surface, ()| {
            Ok(surface.0.current().map(Image))
        });
    }
}

pub fn register(lua: &Lua, ui: &Table) -> Result<()> {
    ui.set(
        "surface",
        lua.create_function(|_, ()| Ok(Surface(graphics::Surface::new())))?,
    )?;
    ui.set(
        "image",
        element(lua, |_, (value, props): (AnyUserData, Option<Table>)| {
            let source = if let Ok(image) = value.borrow::<Image>() {
                ImageSource::Image(image.0.clone())
            } else if let Ok(surface) = value.borrow::<Surface>() {
                ImageSource::Surface(surface.0.clone())
            } else {
                return Err(Error::runtime("expected an image or surface"));
            };
            Ok((Node::Leaf(Visual::Image(source)), props))
        })?,
    )
}
