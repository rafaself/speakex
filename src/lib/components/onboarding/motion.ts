export const standardEase = (t: number) => 1 - (1 - t) ** 3;

export function motionEnabled() {
  return typeof window !== "undefined" && typeof Element.prototype.animate === "function" &&
    typeof window.matchMedia === "function" && !window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export function disclosureMotion() {
  return { duration: motionEnabled() ? 200 : 0, easing: standardEase };
}
