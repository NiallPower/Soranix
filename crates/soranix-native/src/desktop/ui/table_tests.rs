use super::*;
use glib::translate::{IntoGlib, ToGlibPtr, ToGlibPtrMut};
use gtk::gdk::{self, EventType, ModifierType};

const LEFT: i32 = 255;
const RIGHT: i32 = 14;

fn capture(window: &gtk::OffscreenWindow, name: &str) {
    if let Some(directory) = std::env::var_os("SORANIX_LIBRARY_PICTURES") {
        let path = PathBuf::from(directory).join(name);
        window.queue_draw();
        gtk::test_widget_wait_for_draw(window);
        window.pixbuf().unwrap().savev(path, "png", &[]).unwrap();
    }
}

fn songs(kind: &str, service: usize, dated: bool) -> Vec<Track> {
    (1..=30)
        .map(|i| Track {
            title: format!("Song {i} with a deliberately long title for the Library"),
            artist: if kind == "album" {
                "2026".into()
            } else {
                "An artist with a long name".into()
            },
            album: "An album with an equally long name".into(),
            kind: kind.into(),
            service,
            dur: 220_000 + i * 1000,
            added: dated.then_some(1_798_000_000),
            ..Track::empty()
        })
        .collect()
}

fn settle(window: &gtk::OffscreenWindow) {
    window.check_resize();
    while gtk::events_pending() {
        gtk::main_iteration_do(false);
    }
}

#[test]
#[ignore = "uses GTK's display backend"]
fn inverting_the_library_selection_only_picks_visible_rows() {
    gtk::init().unwrap();
    let table = Table::new(true);
    let song = Track { title: "Same song".into(), ..Track::empty() };
    table.fill(&vec![song; 6]);
    let selection = table.tree.selection();
    assert!(!table.has_partial_selection());
    selection.select_all();
    assert!(!table.has_partial_selection());
    table.invert_selection();
    assert!(table.selected().is_empty());
    table.select(1);
    assert!(table.has_partial_selection());
    table.invert_selection();
    assert_eq!(table.selected(), [0, 2, 3, 4, 5]);

    table.show_matching(Some(&[1, 3, 5]));
    table.select(1);
    selection.select_path(&table.row_path(5).unwrap());
    assert!(table.has_partial_selection());
    table.invert_selection();
    assert_eq!(table.selected(), [3]);
    table.invert_selection();
    assert_eq!(table.selected(), [1, 5]);
    selection.select_all();
    assert!(!table.has_partial_selection());
}

#[test]
#[ignore = "uses GTK's display backend to render offscreen"]
fn picking_album_rows_selects_only_the_matching_playlist_rows() {
    gtk::init().unwrap();
    let table = Table::new(false);
    let window = gtk::OffscreenWindow::new();
    window.add(&table.scroll);
    window.show_all();

    let folder = std::env::current_dir().unwrap().join("Album");
    let mut first = Track::file(&folder.join("CD1").join("01.wav")).unwrap();
    first.album = "Album".into();
    let mut second = Track::file(&folder.join("CD2").join("01.wav")).unwrap();
    second.album = "Album".into();
    let other = Track::stream("https://example.invalid/radio").unwrap();
    let tracks = [second, other, first.clone(), first];
    table.fill(&tracks);
    table.select(1);
    assert_eq!(table.selected(), [1]);

    let rows = local::playlist_album_rows(&tracks, 2).unwrap();
    table.select_rows(rows);
    assert_eq!(table.selected(), [0, 2, 3]);
}

#[test]
#[ignore = "uses GTK's display backend to render offscreen"]
fn picking_duplicate_rows_selects_only_later_copies() {
    gtk::init().unwrap();
    let table = Table::new(false);
    let window = gtk::OffscreenWindow::new();
    window.add(&table.scroll);
    window.show_all();

    let song = |id: &str| Track { id: id.into(), service: SP, ..Track::empty() };
    let mut q = Queue::default();
    q.replace(vec![song("a"), song("b"), song("a"), song("c"), song("b"), song("a")]);
    q.select(4);
    q.toggle_shuffle();
    table.fill(&q.tracks);
    table.select(0);

    table.select_rows(q.duplicate_rows());
    assert_eq!(table.selected(), [2, 4, 5]);
    assert_eq!(q.index(), Some(4));
    assert_eq!(q.tracks.len(), 6);
}

fn drag_header(
    window: &gtk::OffscreenWindow,
    across: &gtk::Adjustment,
    col: &TreeViewColumn,
    by: f64,
) {
    let edge = col.x_offset() + col.width();
    across.set_value(f64::from(edge + 4) - across.page_size());
    settle(window);
    let header = col.button().unwrap().window().unwrap();
    let edge = col.x_offset() + col.width();
    let handle = header
        .children()
        .into_iter()
        .find(|w| {
            let (x, _, width, _) = w.geometry();
            w.is_input_only() && width <= 12 && (x + width / 2 - edge).abs() <= 4
        })
        .unwrap_or_else(|| panic!("resize handle for {:?} at {edge}", col.title()));
    let pointer = handle.display().default_seat().unwrap().pointer().unwrap();
    let (_, root_x, root_y) = handle.origin();
    for (kind, x, state) in [
        (EventType::ButtonPress, 3., ModifierType::empty()),
        (EventType::MotionNotify, 3. + by, ModifierType::BUTTON1_MASK),
        (
            EventType::ButtonRelease,
            3. + by,
            ModifierType::BUTTON1_MASK,
        ),
    ] {
        let mut event = gdk::Event::new(kind);
        event.set_device(Some(&pointer));
        // SAFETY: the event type selects the corresponding GDK union member.
        // The event owns the reference installed in its window field.
        unsafe {
            let raw: *mut gdk::ffi::GdkEvent = event.to_glib_none_mut().0;
            if kind == EventType::MotionNotify {
                let motion = &mut (*raw).motion;
                motion.window = handle.to_glib_full();
                motion.x = x;
                motion.y = 5.;
                motion.x_root = f64::from(root_x) + x;
                motion.y_root = f64::from(root_y) + 5.;
                motion.state = state.into_glib();
            } else {
                let button = &mut (*raw).button;
                button.window = handle.to_glib_full();
                button.x = x;
                button.y = 5.;
                button.x_root = f64::from(root_x) + x;
                button.y_root = f64::from(root_y) + 5.;
                button.state = state.into_glib();
                button.button = 1;
            }
        }
        gtk::main_do_event(&mut event);
    }
    settle(window);
}

#[test]
#[ignore = "uses GTK's display backend to render offscreen"]
fn library_columns_stay_in_the_frame_offscreen() {
    gtk::init().unwrap();
    gstreamer::init().unwrap();
    let table = Table::new(true);
    table.fill(&songs("", SP, true));
    table.show_order(Some((1, true)));
    let window = gtk::OffscreenWindow::new();
    let fixed = gtk::Fixed::new();
    window.add(&fixed);
    let frame_area = gtk::DrawingArea::new();
    let mut player = Player::for_tests();
    player.classic = false;
    player.art = skin::wear("Classic", true).unwrap();
    let player = Rc::new(RefCell::new(player));
    let painted = player.clone();
    put(&fixed, &frame_area, 0, 0, 720, 320);
    frame_area.connect_draw(move |area, c| {
        frame(
            &painted.borrow(),
            c,
            "SORANIX LIBRARY",
            (area.width_request(), area.height_request()),
            [true, false],
        );
        glib::Propagation::Proceed
    });
    let pages = gtk::Stack::new();
    pages.add_named(&table.scroll, "rows");
    let content = gtk::Box::new(gtk::Orientation::Vertical, 3);
    content.pack_start(&pages, true, true, 0);
    put(&fixed, &content, LEFT, 101, 720 - LEFT - RIGHT, 175);
    table.tree.column(4).unwrap().set_fixed_width(600);
    window.show_all();
    settle(&window);
    capture(&window, "after.png");
    let right = Cell::new(RIGHT);
    let assert_inside = |width| {
        assert_eq!(
            window.allocated_width(),
            width,
            "columns grew the offscreen Library"
        );
        let bar = table.scroll.vscrollbar().unwrap();
        assert!(bar.is_child_visible());
        for widget in [
            table.scroll.clone().upcast(),
            table.tree.clone().upcast(),
            bar,
            table.scroll.hscrollbar().unwrap(),
        ] {
            if widget.is_child_visible() {
                let (x, _) = widget.translate_coordinates(&fixed, 0, 0).unwrap();
                assert!(
                    x >= LEFT && x + widget.allocated_width() <= width - right.get(),
                    "{}",
                    widget.type_()
                );
            }
        }
    };
    assert_inside(720);
    let across = table.scroll.hadjustment();
    assert!(across.upper() > across.page_size());
    across.set_value(across.upper());
    settle(&window);
    assert_inside(720);
    assert_eq!(across.value(), across.upper() - across.page_size());
    capture(&window, "after-right.png");
    table.reset_columns();
    settle(&window);
    assert_eq!(across.value(), across.lower());
    assert!(
        across.upper() <= across.page_size(),
        "ordinary dated rows should fit"
    );
    capture(&window, "after-default.png");

    table.fill(&songs("album", SP, true));
    for col in table.tree.columns() {
        assert!(col.is_visible());
        table.reset_columns();
        settle(&window);
        let before = col.fixed_width();
        drag_header(&window, &across, &col, 900.);
        assert!(
            col.fixed_width() > before,
            "right drag for {:?}",
            col.title()
        );
        assert_inside(720);
        let all_the_way_left = -f64::from(col.width() + 100);
        drag_header(&window, &across, &col, all_the_way_left);
        assert!(
            col.fixed_width() <= col.min_width(),
            "left drag for {:?}",
            col.title()
        );
        assert!(
            col.width() >= col.min_width(),
            "left drag clipped {:?}",
            col.title()
        );
        assert_inside(720);
    }

    table.reset_columns();
    let artist = table.tree.column(2).unwrap();
    artist.set_fixed_width(600);
    for width in [1050, 720] {
        frame_area.set_width_request(width);
        content.set_width_request(width - LEFT - RIGHT);
        window.resize(width, 320);
        for (kind, service, dated, year) in [
            ("", 0, false, false),
            ("", SP, true, false),
            ("playlist", YT, false, false),
            ("podcast", SP, true, false),
            ("album", YT, false, true),
            ("artist", sc_login::SC, false, false),
        ] {
            table.fill(&songs(kind, service, dated));
            settle(&window);
            assert_inside(width);
            assert_eq!(artist.fixed_width(), 600);
            assert_eq!(table.tree.column(Table::ADDED).unwrap().is_visible(), dated);
            assert_eq!(table.tree.column(Table::YEAR).unwrap().is_visible(), year);
        }
    }

    let time = table.tree.column(4).unwrap();
    let before = time.min_width();
    let css = gtk::CssProvider::new();
    css.load_from_data(b"treeview { font: 24px Arial; }")
        .unwrap();
    table
        .tree
        .style_context()
        .add_provider(&css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    table.fill(&songs("", SP, true));
    let mut plain = skin::wear("Classic", false).unwrap();
    plain.look.bottom = None;
    let [wal, wmz] = skin::modern_frame_fixtures();
    for (name, art) in [
        wal,
        wmz,
        ("plain-frame", plain),
        ("no-skin", skin::wear("Soranix", true).unwrap()),
    ] {
        let mut p = player.borrow_mut();
        p.classic = name == "no-skin";
        p.art = art;
        let rail = if p.classic {
            0
        } else if p.art.look.bottom.is_none() {
            FALLBACK_FRAME_SIDES.1
        } else {
            p.art.get("gR").map_or(0, |s| s.w)
        };
        drop(p);
        right.set(6.max(rail + 2));
        content.set_width_request(720 - LEFT - right.get());
        frame_area.queue_draw();
        settle(&window);
        assert_inside(720);
        assert_eq!(artist.fixed_width(), 600);
        capture(&window, &format!("after-{name}.png"));
    }
    assert!(time.min_width() > before);
}
