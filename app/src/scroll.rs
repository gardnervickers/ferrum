//! Touch scrolling: lists stop where the finger lets go.
//!
//! Slint's flick estimates the finger's speed from when each touch event is
//! *handled*, not when it happened (winit gives no event time). While the
//! screen is drawing a frame the events queue up and are then handled in a
//! burst, a millisecond or less apart, so letting go of a moving list read
//! as a very fast or zero-speed fling: the list shot to the end (or the top)
//! or stopped dead at random. Gardner saw exactly that on the TOOLS table.
//!
//! With the reduced-motion preference Slint's Flickable (and every ListView)
//! does no fling and no spring-back: content follows the finger while it is
//! down and stays where it was let go, clamped to the ends. The preference
//! changes nothing else in Slint 1.19 (Flickable and the ListView's
//! scroll-into-view are its only readers). Re-check on a Slint upgrade.

use i_slint_core::window::WindowInner;
use i_slint_core::MotionPreference;

pub fn stop_on_release(window: &slint::Window) {
    WindowInner::from_pub(window).context().set_motion_preference(MotionPreference::Reduced);
}

