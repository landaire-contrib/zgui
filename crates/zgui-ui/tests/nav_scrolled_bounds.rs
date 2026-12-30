//! Where an element inside a scrolled column of a pushed navigation page is on the window.

mod desktop;

use core::time::Duration;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use zgui::geom::{CssPx, Point};
use zgui::prelude::*;
use zgui::view;
use zgui_ui::prelude::*;

use crate::desktop::stage::Stage;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Route {
    Root,
    Entry,
}

const SHEET: &str = "
.app { position: fixed; left: 0; top: 0; right: 0; bottom: 0; display: flex;
       flex-direction: column }
.body { display: flex; flex-direction: column; flex: 1; min-height: 0; overflow-y: auto }
.fade { display: flex; flex-direction: column; flex: none; gap: 12px;
        animation: fade 180ms both }
@keyframes fade { from { opacity: 0; } to { opacity: 1; } }
.hero { display: flex; height: 166px; flex: none }
.rest { display: block; height: 2000px; flex: none }
";

/// The top of the hero and of the column, and the column's offset, each time the column scrolls.
type Readings = Rc<RefCell<Vec<(f32, f32, f32)>>>;

/// The header of a scrolled column stays the column's top less the offset, while a finger pans the
/// column and while it coasts after the finger lifts.
#[test]
fn a_header_in_a_scrolled_pushed_page_moves_by_the_scroll_offset() {
    let path_cell: Rc<Cell<Option<NavPath<Route>>>> = Rc::new(Cell::new(None));
    let readings: Readings = Rc::new(RefCell::new(Vec::new()));
    let (path_out, readings_in) = (Rc::clone(&path_cell), Rc::clone(&readings));
    let mut stage = Stage::open(SHEET, move || {
        let path = NavPath::new(Route::Root);
        path_out.set(Some(path));
        let readings = Rc::clone(&readings_in);
        view! {
            column(class = "app") {
                NavStack(path = path, page = move |route: Route| {
                    let readings = Rc::clone(&readings);
                    let body = NodeRef::new();
                    let hero = NodeRef::new();
                    let scrolled = move |ev: &mut EventCx<'_, zgui::view::events::Scroll>| {
                        if route != Route::Entry {
                            return;
                        }
                        let (Some(header), Some(column)) =
                            (hero.window_bounds(), body.window_bounds())
                        else {
                            return;
                        };
                        readings.borrow_mut().push((
                            header.origin.y.0,
                            column.origin.y.0,
                            ev.offset.y.0 * body.scale(),
                        ));
                    };
                    view! {
                        NavPage(title = "Entry") {
                            column(node_ref = body, class = "body", on:scroll = scrolled) {
                                column(class = "fade") {
                                    column(node_ref = hero, class = "hero") { text {"Title"} }
                                    column(class = "rest") {}
                                }
                            }
                        }
                    }
                })
            }
        }
    });
    stage.settle();
    path_cell
        .get()
        .expect("the stack was built")
        .push(Route::Entry);
    stage.settle();
    stage.hold(Duration::from_millis(800));

    stage.pan(
        Point::new(CssPx(200.0), CssPx(350.0)),
        Point::new(CssPx(200.0), CssPx(150.0)),
        20.0,
    );
    stage.hold(Duration::from_millis(1500));

    let readings = readings.borrow();
    assert!(
        readings.iter().any(|(_, _, offset)| *offset > 300.0),
        "the column scrolled: {readings:?}"
    );
    for &(hero, body, offset) in readings.iter() {
        // Fragments snap to whole device pixels, and the offset does not.
        assert!(
            (hero - (body - offset)).abs() <= 1.0,
            "at offset {offset} the hero is at {hero}, and the column's top less the offset is {}",
            body - offset
        );
    }
}
