import React from "react";
import { motion } from "framer-motion";
import { Activity } from "../../activities/types";
import { useAlbumArt } from "./useAlbumArt";
import { AudioBars } from "./AudioBars";
import { TimerIcon } from "./Timer";
import { FocusRing } from "./Focus";
import { CalendarClock } from "lucide-react";
import "./SplitBubble.css";
import { SPRING } from "../../motion/springs";

interface SplitBubbleProps {
  activity: Activity;
  size: number;
  gap: number;
  /** Hanging from the top edge (square top) rather than floating (round). */
  docked: boolean;
  onClick: () => void;
}

/** Minimal view of the secondary activity, detached beside the pill. */
export const SplitBubble: React.FC<SplitBubbleProps> = ({ activity, size, gap, docked, onClick }) => {
  return (
    <motion.button
      type="button"
      className="split-bubble"
      style={{ width: size, height: size, left: `calc(100% + ${gap}px)`, borderRadius: docked ? `0 0 ${size / 2}px ${size / 2}px` : "50%" }}
      initial={{ x: -(size + gap), scale: 0.4, opacity: 0, originY: 0 }}
      animate={{ x: 0, scale: 1, opacity: 1 }}
      exit={{ x: -(size + gap), scale: 0.4, opacity: 0 }}
      transition={SPRING.quick}
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
      data-no-drag="true"
      aria-label={activity.kind === "media" ? "Open media" : "Open activity"}
    >
      {activity.kind === "media" ? (
        <MediaMinimal activity={activity} />
      ) : activity.kind === "timer" ? (
        <TimerIcon />
      ) : activity.kind === "session" ? (
        <FocusRing state={activity.state} size={22} stroke={2.5} />
      ) : activity.kind === "meeting" ? (
        <CalendarClock size={16} strokeWidth={2.2} color="var(--red)" />
      ) : (
        <span className="split-bubble-dot" />
      )}
    </motion.button>
  );
};

const MediaMinimal: React.FC<{ activity: Extract<Activity, { kind: "media" }> }> = ({ activity }) => {
  const art = useAlbumArt(activity.session);
  const playing = activity.session.isPlaying;
  return (
    <>
      {art && <img className="split-bubble-art" src={art} alt="" draggable={false} />}
      <AudioBars className={`split-bubble-eq ${art ? "over-art" : ""}`} barClass="split-bubble-bar" count={4} playing={playing} />
    </>
  );
};

export default SplitBubble;
