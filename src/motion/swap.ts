import type { MotionProps } from "framer-motion";
import { SPRING } from "./springs";

const EASE_OUT: [number, number, number, number] = [0.2, 0, 0, 1];
const EASE_IN: [number, number, number, number] = [0.4, 0, 1, 1];

/**
 * How content changes inside the island, the way Apple's Dynamic Island does
 * it: the old content blurs, shrinks a little and fades out quickly; the new
 * content follows a beat later, coming in from a blur on a smooth spring.
 * Leaving is faster than arriving, so the two never fight for attention.
 */
export const swap = (scale = 0.92, blur = 8): Pick<MotionProps, "initial" | "animate" | "exit"> => ({
  initial: { opacity: 0, scale, filter: `blur(${blur}px)` },
  animate: {
    opacity: 1,
    scale: 1,
    filter: "blur(0px)",
    transition: {
      ...SPRING.smooth,
      delay: 0.06,
      opacity: { duration: 0.22, delay: 0.06, ease: EASE_OUT },
      filter: { duration: 0.26, delay: 0.06, ease: EASE_OUT },
    },
  },
  exit: {
    opacity: 0,
    scale,
    filter: `blur(${blur}px)`,
    transition: { duration: 0.14, ease: EASE_IN },
  },
});

/** Swapping one compact activity for another in the pill. */
export const PILL_SWAP = swap(0.9, 8);
/** Switching tabs in the open island: a gentler change, inside a big surface. */
export const TAB_SWAP = swap(0.98, 6);
