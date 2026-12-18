/**
 * Springs the way Apple defines them: a perceived duration and a bounce,
 * as in SwiftUI's `.spring(duration:bounce:)`, `.smooth`, `.snappy` and
 * `.bouncy`. Converted to the stiffness and damping Framer Motion wants
 * (mass 1): stiffness = (2π / duration)², damping = 4π (1 − bounce) / duration.
 * Bounce 0 never overshoots; the damping ratio is exactly 1 − bounce.
 */
export function appleSpring(duration: number, bounce = 0) {
  const omega = (2 * Math.PI) / duration;
  return {
    type: "spring" as const,
    stiffness: omega * omega,
    damping: (4 * Math.PI * (1 - bounce)) / duration,
    mass: 1,
  };
}

/** The island's springs, named after Apple's presets. */
export const SPRING = {
  /** No overshoot: `.smooth`. */
  smooth: appleSpring(0.4, 0),
  /** A hint of bounce: `.snappy`, the Dynamic Island's feel. */
  snappy: appleSpring(0.4, 0.15),
  /** Playful: `.bouncy`. */
  bouncy: appleSpring(0.45, 0.3),
  /** Rows and small pieces moving in a list. */
  quick: appleSpring(0.3, 0.15),
  /** A control answering a tap (play/pause morph). */
  tap: appleSpring(0.25, 0.1),
  /** The squish while the island is pressed. */
  press: appleSpring(0.25, 0.3),
};
