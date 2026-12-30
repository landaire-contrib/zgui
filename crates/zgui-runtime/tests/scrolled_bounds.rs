//! Where an element inside a scrolled column is on the window.
//!
//! `NodeRef::window_bounds` and `Window::box_with_class` answer in window space, so a header in a
//! column scrolled by N is N above where it was. `NodeRef::bounds` answers relative to the parent
//! and does not move.

mod support;

use std::cell::Cell;
use std::rc::Rc;

use zgui_geom::{DevicePx, Point};
use zgui_view::{BuildCx, IntoView, NodeRef, ScrollBehavior, ScrollTarget, View};

/// A column under a 40 pixel strip, holding a header 410 pixels down its content. With `.page`,
/// the column sits in a box that slid in with a transform animation.
const CSS: &str = "
.root { display: flex; flex-direction: column; width: 400px; height: 300px }
.top { display: block; height: 40px; flex: none }
.page { display: flex; flex-direction: column; flex: 1; min-height: 0;
        animation: slide 180ms linear both }
@keyframes slide { from { transform: translateX(100%); } to { transform: translateX(0%); } }
.list { display: flex; flex-direction: column; flex: 1; min-height: 0; overflow-y: scroll;
        padding-top: 10px }
.gap { display: block; height: 400px; flex: none }
.head { display: block; height: 30px; flex: none; margin-left: 5px }
.rest { display: block; height: 2000px; flex: none }
";

/// A window holding the column, and handles on the column and its header.
fn open(
    in_page: bool,
) -> (
    zgui_platform_headless::Harness<zgui_runtime::Runtime>,
    NodeRef,
    NodeRef,
) {
    let refs = Rc::new(Cell::new(None::<(NodeRef, NodeRef)>));
    let held = Rc::clone(&refs);
    let mut harness = support::app_with_text(CSS, move |cx: &mut BuildCx<'_>| {
        let list = NodeRef::new();
        let head = NodeRef::new();
        held.set(Some((list, head)));
        let column = zgui_elements::column()
            .class("list")
            .node_ref(list)
            .child(zgui_elements::column().class("gap"))
            .child(zgui_elements::column().class("head").node_ref(head))
            .child(zgui_elements::column().class("rest"));
        let root = zgui_elements::column()
            .class("root")
            .child(zgui_elements::column().class("top"));
        let root = if in_page {
            root.child(zgui_elements::column().class("page").child(column))
        } else {
            root.child(column)
        };
        Box::new(root.into_view().build(cx))
    });
    harness.settle(8);
    // Past the end of the slide, when there is one.
    for _ in 0..12 {
        harness.advance(std::time::Duration::from_millis(20));
        harness.pump();
    }
    harness.settle(8);
    let (list, head) = refs.get().expect("the view was built");
    (harness, list, head)
}

fn header_moves_by_the_offset(in_page: bool) {
    let (mut harness, list, head) = open(in_page);
    let window_before = head.window_bounds().expect("the header was laid out");
    let parent_before = head.bounds().expect("the header was laid out");
    assert_eq!(
        window_before.origin.y.0, 450.0,
        "the strip, the padding and the gap"
    );

    list.scroll_to(
        ScrollTarget::Offset(Point::new(DevicePx(0.0), DevicePx(250.0))),
        ScrollBehavior::Instant,
    );
    harness.settle(8);
    assert_eq!(list.scroll_offset().y.0, 250.0);

    let window_after = head.window_bounds().expect("the header was laid out");
    assert_eq!(window_after.origin.y.0, 200.0, "450 less the offset");
    assert_eq!(window_after.origin.x, window_before.origin.x);
    assert_eq!(window_after.size, window_before.size);
    let by_class = harness
        .app()
        .windows()
        .first()
        .expect("the application opened a window")
        .box_with_class("head");
    assert_eq!(by_class, Some(window_after));
    assert_eq!(
        head.bounds(),
        Some(parent_before),
        "the place in the parent does not scroll"
    );
}

#[test]
fn a_header_in_a_scrolled_column_moves_up_by_the_offset() {
    header_moves_by_the_offset(false);
}

#[test]
fn a_header_in_a_scrolled_column_of_a_page_that_slid_in_moves_up_by_the_offset() {
    header_moves_by_the_offset(true);
}
