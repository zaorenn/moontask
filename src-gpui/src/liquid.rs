//! Liquid glass under this app's window: what is really behind it, blurred, tinted and bent at the edge, live (crates/rf-glass), cut to
//! the numbers of the shared FoolMoon look. The window itself paints see-through over it. The rest is kept the same in MoonTerm.

use foolmoon_core::{Look, theme::Glass};
use rf_glass::{GlassOptions, GlassState, Material};

/// Whether this look is liquid glass and this PC can show it now (not over a remote session, on a saved battery or with Windows'
/// transparency effects off).
pub fn wanted(look: &Look) -> bool {
    look.material.liquid() && look.finish.clear > 0.02 && rf_glass::allowed() && !foolmoon_core::system::battery_saver()
}

fn made_of(g: &Glass) -> Material {
    let c = |shift: u32| ((g.tint.0 >> shift) & 255) as f32 / 255.;
    Material {
        sigma: g.sigma as f32,
        saturate: g.saturate as f32,
        gain: g.gain as f32,
        lift: g.lift as f32,
        tint: [c(24), c(16), c(8)],
        density: g.density as f32,
        refract: g.refract as f32,
        fringe: g.fringe as f32,
        reflect: g.reflect as f32,
        angle: g.angle as f32,
    }
}

/// Puts the look's glass under the window, or changes the glass it has. False when there is none to be had: the window then keeps
/// the backdrop Windows gives it.
pub fn put(hwnd: isize, look: &Look) -> bool {
    if matches!(rf_glass::state(hwnd), GlassState::Failed(_)) {
        return false;
    }
    rf_glass::set_material(Some(hwnd), Some(made_of(&look.glass)));
    rf_glass::attach_with(hwnd, GlassOptions::window(!look.tokens.light))
}

/// Takes the glass off again.
pub fn take(hwnd: isize) {
    if !matches!(rf_glass::state(hwnd), GlassState::Off) {
        rf_glass::detach(hwnd);
    }
}
