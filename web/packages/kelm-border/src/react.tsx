import { createElement, forwardRef, useEffect, useImperativeHandle, useRef } from "react";
import type { ReactNode, CSSProperties } from "react";
import type { KelmBorderElement } from "./index";

export interface KelmBorderProps {
  /** Uniform margin in CSS px; bottom is scaled by `bottomRatio`. */
  margin?: number;
  bottomRatio?: number;
  /** Explicit margins override `margin`/`bottomRatio`. */
  margins?: { top: number; right: number; bottom: number; left: number };
  /** Omit for a stable per-page seed. */
  seed?: number;
  /** Built-in species name, e.g. "grapevine" or "rose". */
  species?: string;
  ink?: string;
  paper?: string;
  /** Rule set: "auto" picks from the band width; "wave" is the narrow-frame form. */
  tier?: "auto" | "rules" | "wave" | "scroll";
  debug?: boolean;
  /** Grow the border in on load (`true` or "load"), or also after every resize ("always"). */
  animate?: "load" | "always" | boolean;
  /** Length of the growth animation, seconds. */
  animateSeconds?: number;
  className?: string;
  style?: CSSProperties;
  children?: ReactNode;
  onRender?: (detail: { width: number; height: number; seed: number; generateMs: number; bytes: number }) => void;
}

/**
 * React wrapper for <kelm-border>. Call `registerKelmBorder` once at
 * startup (after wasm init) before mounting.
 */
export const KelmBorder = forwardRef<KelmBorderElement | null, KelmBorderProps>(function KelmBorder(
  { margin = 72, bottomRatio = 1.4, margins, seed, species, ink, paper, tier, debug, animate, animateSeconds, className, style, children, onRender },
  ref,
) {
  const el = useRef<KelmBorderElement | null>(null);
  useImperativeHandle(ref, () => el.current as KelmBorderElement, []);

  useEffect(() => {
    const node = el.current;
    if (!node || !onRender) return;
    const handler = (e: Event) => onRender((e as CustomEvent).detail);
    node.addEventListener("kelm-render", handler);
    return () => node.removeEventListener("kelm-render", handler);
  }, [onRender]);

  const attrs: Record<string, string | undefined> = {
    margin: margins ? undefined : String(margin),
    "bottom-ratio": margins ? undefined : String(bottomRatio),
    margins: margins ? `${margins.top} ${margins.right} ${margins.bottom} ${margins.left}` : undefined,
    seed: seed === undefined ? undefined : String(seed),
    species,
    ink,
    paper,
    tier,
    debug: debug ? "" : undefined,
    animate: animate === true ? "load" : animate || undefined,
    "animate-seconds": animateSeconds === undefined ? undefined : String(animateSeconds),
    class: className,
  };
  for (const k of Object.keys(attrs)) if (attrs[k] === undefined) delete attrs[k];

  return createElement("kelm-border", { ref: el, style, ...attrs }, children);
});
