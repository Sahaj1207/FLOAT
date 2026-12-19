import React, { useRef } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { SPRING } from "../../motion/springs";
import "./NumericText.css";

/**
 * Numbers that roll, like SwiftUI's `.contentTransition(.numericText())`:
 * when the text changes, each digit that changed slides out and the new one
 * slides in, blurring as it moves: up when the number grows, down when it
 * shrinks. Digits that didn't change, and everything that isn't a digit,
 * stay put. Figures are tabular, so the text never jiggles sideways.
 */
export const NumericText: React.FC<{ value: string; className?: string }> = ({ value, className }) => {
  const previous = useRef(value);
  const direction = useRef(1);
  if (previous.current !== value) {
    const before = parseFloat(previous.current.replace(/[^0-9.]/g, ""));
    const after = parseFloat(value.replace(/[^0-9.]/g, ""));
    if (!isNaN(before) && !isNaN(after) && after !== before) direction.current = after > before ? 1 : -1;
    previous.current = value;
  }
  const dir = direction.current;
  return (
    <span className={`numeric-text ${className ?? ""}`} aria-label={value}>
      {Array.from(value).map((char, i) =>
        /[0-9]/.test(char) ? (
          <span key={`${i}-${value.length}`} className="numeric-slot" aria-hidden>
            <AnimatePresence mode="popLayout" initial={false} custom={dir}>
              <motion.span
                key={char}
                className="numeric-digit"
                custom={dir}
                variants={{
                  enter: (d: number) => ({ y: `${0.55 * d}em`, opacity: 0, filter: "blur(3px)" }),
                  center: { y: 0, opacity: 1, filter: "blur(0px)" },
                  leave: (d: number) => ({ y: `${-0.55 * d}em`, opacity: 0, filter: "blur(3px)" }),
                }}
                initial="enter"
                animate="center"
                exit="leave"
                transition={{ ...SPRING.snappy, opacity: { duration: 0.18 }, filter: { duration: 0.18 } }}
              >
                {char}
              </motion.span>
            </AnimatePresence>
          </span>
        ) : (
          <span key={`${i}-${char}`} aria-hidden>
            {char}
          </span>
        )
      )}
    </span>
  );
};
