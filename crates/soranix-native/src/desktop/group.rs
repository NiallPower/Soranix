use super::*;
use gtk::gdk::WindowState;
#[derive(Default)]
pub(super) struct WindowGroup {
    pub visible: RefCell<Option<Vec<bool>>>,
    comments: Cell<bool>,
    milk: Cell<bool>,
    small: Cell<bool>,
    background: Cell<bool>,
    parking: Cell<bool>,
    raising: Cell<bool>,
    last_raise: Cell<Option<std::time::Instant>>,
}
/// Does something with a window and leaves the focus where it is. On Windows GTK takes the focus
/// for every window that it shows or raises, so one click on the player went through all its
/// windows, and a taskbar that hides itself came up each time. It only moves a window up that
/// says it doesn't take the focus, and shows it without the focus only when told so.
fn quietly(w: &gtk::Window, job: impl FnOnce()) {
    let (takes, shown) = (w.accepts_focus(), w.gets_focus_on_map());
    if cfg!(windows) {
        w.set_accept_focus(false);
        w.set_focus_on_map(false)
    }
    job();
    w.set_accept_focus(takes);
    w.set_focus_on_map(shown)
}
/// Brings a window above the others.
fn lift(w: &gtk::Window) {
    if let Some(gw) = w.window() {
        quietly(w, || gw.raise())
    }
}
/// Shows a window that was put away with the player.
fn show_again(w: &gtk::Window) {
    w.set_skip_taskbar_hint(true);
    quietly(w, || w.show());
}
/// Whether the desktop ignored the wish to minimize. `away`: the other windows are still hidden
/// for it. Wayland never tells that a window is minimized, only that it lost the focus.
fn not_minimized(away: bool, minimized: bool, focused: bool) -> bool {
    away && !minimized && focused
}
#[test]
fn the_windows_come_back_only_where_the_desktop_does_not_minimize() {
    assert!(not_minimized(true, false, true));
    for (away, minimized, focused) in [
        // Windows and X11 say that it is minimized, some before the focus is gone.
        (true, true, false),
        (true, true, true),
        // Wayland takes the focus away and says no more.
        (true, false, false),
        // It is back already, or in the tray.
        (false, false, true),
        (false, false, false),
        (false, true, true),
        (false, true, false),
    ] {
        assert!(!not_minimized(away, minimized, focused), "{away} {minimized} {focused}");
    }
}
impl App {
    fn raise_group(&self) {
        if self.group.background.get()
            || self.group.visible.borrow().is_some()
            || self.group.raising.get()
        {
            return;
        }
        if let Some(last) = self.group.last_raise.get() {
            if last.elapsed() < Duration::from_millis(250) {
                return;
            }
        }
        self.group.raising.set(true);
        self.group.last_raise.set(Some(std::time::Instant::now()));
        for w in &self.windows[1..] {
            if w.is_visible() {
                lift(w)
            }
        }
        for w in self.now.comments.get().into_iter().chain(self.milk_window()).chain(self.small_window()) {
            if w.is_visible() {
                lift(w)
            }
        }
        lift(&self.windows[0]);
        self.group.raising.set(false);
    }
    fn park_panels(&self) {
        if self.group.visible.borrow().is_some() {
            return;
        }
        self.group
            .visible
            .replace(Some(self.windows.iter().map(|w| w.is_visible()).collect()));
        self.group.parking.set(true);
        for w in &self.windows[1..] {
            w.hide()
        }
        self.group.small.set(self.small_window().is_some_and(|w| w.is_visible()));
        self.park_small(true);
        if let Some(w) = self.now.comments.get() {
            self.group.comments.set(w.is_visible());
            w.hide()
        }
        if let Some(w) = self.milk_window() {
            self.group.milk.set(w.is_visible());
            w.hide()
        }
        self.group.parking.set(false);
    }
    pub(super) fn minimize_group(self: &Rc<Self>) {
        if self.group.visible.borrow().is_some() {
            return;
        }
        self.park_panels();
        self.windows[0].iconify();
        // Some desktops don't minimize windows. Only the player would be left then, much like in
        // mini mode, and the button would do nothing from then on.
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(500), move || {
            let Some(a) = weak.upgrade() else { return };
            let main = &a.windows[0];
            let away = a.group.visible.borrow().is_some() && !a.group.background.get();
            let small = main.window().is_some_and(|w| w.state().contains(WindowState::ICONIFIED));
            if not_minimized(away, small, main.is_active()) {
                a.restore_panels();
                a.raise_group();
                a.flash("THIS DESKTOP DOESN'T MINIMIZE WINDOWS", 4000)
            }
        });
    }
    pub(super) fn background(&self) {
        self.group.background.set(true);
        self.park_panels();
        self.windows[0].hide()
    }
    pub(super) fn restore_group(self: &Rc<Self>) {
        self.group.background.set(false);
        let main = &self.windows[0];
        main.show();
        main.deiconify();
        self.fit_saved_panel(0);
        self.restore_panels();
        self.raise_group();
        main.present();
    }
    fn restore_panels(self: &Rc<Self>) {
        if self.group.background.get() || self.group.parking.get() {
            return;
        }
        let Some(snapshot) = self.group.visible.take() else {
            return;
        };
        for (i, (w, visible)) in self.windows.iter().zip(snapshot).enumerate().skip(1) {
            if visible {
                show_again(w);
                w.deiconify();
                self.fit_saved_panel(i);
                lift(w)
            }
        }
        if self.group.small.replace(false) && self.mini.borrow().is_none() {
            self.park_small(false);
            if let Some(w) = self.small_window().filter(|w| w.is_visible()) {
                fit_window(w, w.position(), w.size());
            }
        }
        if self.group.comments.replace(false) {
            if let Some(w) = self.now.comments.get() {
                show_again(w);
                lift(w)
            }
        }
        if self.group.milk.replace(false) && !self.milk_seen() {
            self.milkdrop()
        }
        self.sync_now();
    }
    pub(super) fn connect_window_group(self: &Rc<Self>) {
        let main = &self.windows[0];
        // GTK 3 ignores the skip-taskbar hint on Windows. Windows that belong to the main
        // player share its taskbar button and its place in Alt+Tab.
        if cfg!(windows) || main.display().type_().name() == "GdkWaylandDisplay" {
            for w in &self.windows[1..] {
                w.set_transient_for(Some(main));
            }
        }
        let weak = Rc::downgrade(self);
        main.connect_window_state_event(move |_, e| {
            if e.changed_mask().contains(WindowState::ICONIFIED) {
                if let Some(a) = weak.upgrade() {
                    if e.new_window_state().contains(WindowState::ICONIFIED) {
                        a.park_panels()
                    } else {
                        a.fit_saved_panel(0);
                        a.restore_panels();
                        a.raise_group();
                        a.blink();
                        a.run_now_button();
                        a.wake_modern();
                    }
                }
            }
            glib::Propagation::Proceed
        });
        let weak = Rc::downgrade(self);
        self.views[0].connect_map(move |_| {
            if let Some(a) = weak.upgrade() {
                a.blink();
            }
        });
        // Raising the taskbar item brings all visible panels above other apps
        // without calling present() on skip-taskbar panels.
        let weak = Rc::downgrade(self);
        main.connect_is_active_notify(move |w| {
            if w.is_active() && w.window().is_none_or(|win| !win.state().contains(WindowState::ICONIFIED)) {
                if let Some(a) = weak.upgrade() {
                    a.restore_panels();
                    a.raise_group();
                }
            }
        });
    }
    pub(super) fn tray_lost(self: &Rc<Self>) {
        if self.group.background.get() {
            self.restore_group();
            self.minimize_group()
        }
    }
}
