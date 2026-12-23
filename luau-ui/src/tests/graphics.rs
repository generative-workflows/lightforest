use futures_lite::future::block_on;
use gpui::TestAppContext;

use super::support::*;

#[gpui::test]
fn presenting_resizes_the_mounted_image_without_another_build(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local image = require("@media/image")
        local surface = ui.surface()
        assert(surface:current() == nil)
        local function frame(width)
            return image.fromBuffer(buffer.create(width * 4), width, 4, "gray8")
        end
        surface:present(frame(12))
        local snapshot = surface:current()
        local widths = {}
        local built = false
        return {
            widths = widths,
            createView = function()
                return {build = function()
                    assert(not built)
                    built = true
                    return ui.row {
                        ui.image(snapshot, {
                            id = "still", width = 24,
                            onSize = function(event) assert(event.size.height == 8) end,
                        }),
                        ui.image(surface, {
                            id = "preview",
                            onSize = function(event) table.insert(widths, event.size.width) end,
                        }),
                    }
                end}
            end,
            update = function()
                surface:present(frame(20))
                surface:present(frame(32))
                assert(snapshot.width == 12 and surface:current().width == 32)
            end,
        }
        "#,
    )
    .unwrap();
    let (cx, mut events, _) = interactive_view(cx, &mut instance);
    flush_events(cx, &mut instance, &mut events);
    let update = instance.exports().get("update").unwrap();
    block_on(instance.call::<()>(update, ())).unwrap();
    flush_events(cx, &mut instance, &mut events);
    let widths: Vec<u32> = instance.exports().get("widths").unwrap();
    assert_eq!(widths, [12, 32]);
}
