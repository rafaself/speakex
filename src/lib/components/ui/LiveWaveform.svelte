<script lang="ts">
  import { onMount } from "svelte";
  import type { RecordingStatus } from "$lib/native/recording";

  export let snapshot: RecordingStatus | null;

  let canvas: HTMLCanvasElement;
  let updateLevel = (_snapshot: RecordingStatus | null) => {};
  $: updateLevel(snapshot);

  onMount(() => {
    if (typeof ResizeObserver === "undefined") return;
    const drawingContext = canvas.getContext("2d");
    if (!drawingContext) return;
    const context = drawingContext;

    const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
    let width = 0;
    let height = 0;
    let frame: number | null = null;
    let lastDraw = 0;
    let lastSample = 0;
    let color = "";
    let target = 0;
    let strength = 0;
    let phase = 0.55;

    function draw() {
      if (width <= 0 || height <= 0) return;

      const energy = motion.matches ? 0 : strength;
      const amplitude = height * (0.012 + energy * 0.19);
      const rows = 22;
      const columns = 42;
      context.clearRect(0, 0, width, height);
      context.strokeStyle = color;
      context.lineWidth = 0.8;

      function plot(position: number, depth: number, first: boolean) {
        const spread = 0.29 + depth * 0.77;
        const x = width * (0.5 + position * spread);
        const y = height * (0.035 + depth * 0.97 + position * 0.045);
        const envelope = Math.exp(-position * position * 0.55);
        const crest = Math.sin(position * 5.9 + depth * 5.1 - phase * 3.7);
        const ripple = Math.sin(position * 10.7 - depth * 5.5 + phase * 2.2) * 0.32;
        const offset = amplitude * envelope * (crest + ripple) * (0.45 + depth * 0.55);
        if (first) context.moveTo(x, y + offset);
        else context.lineTo(x, y + offset);
      }

      for (let row = 0; row <= rows; row++) {
        const depth = row / rows;
        context.globalAlpha = (0.105 + energy * 0.25) * (0.48 + depth * 0.52);
        context.beginPath();
        for (let column = 0; column <= columns; column++) {
          plot(column / columns * 3.5 - 1.75, depth, column === 0);
        }
        context.stroke();
      }

      context.globalAlpha = 0.045 + energy * 0.105;
      for (let column = 0; column <= columns; column += 2) {
        const position = column / columns * 3.5 - 1.75;
        context.beginPath();
        for (let row = 0; row <= rows; row++) plot(position, row / rows, row === 0);
        context.stroke();
      }
      context.globalAlpha = 1;
    }

    function resize() {
      ({ width, height } = canvas.getBoundingClientRect());
      const scale = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.round(width * scale);
      canvas.height = Math.round(height * scale);
      color = getComputedStyle(canvas).color;
      context.setTransform(scale, 0, 0, scale, 0, 0);
      draw();
    }

    function animate(now: number) {
      frame = null;
      const elapsed = now - lastDraw;
      if (elapsed >= 32) {
        const seconds = Math.min(elapsed, 80) / 1000;
        lastDraw = now;
        const level = now - lastSample < 450 ? target : 0;
        strength += (level - strength) * (1 - Math.exp(-seconds * (level > strength ? 19 : 9)));
        if (level === 0 && strength < 0.005) {
          strength = 0;
          draw();
          return;
        }
        phase += seconds * strength * 2.8;
        draw();
      }
      frame = requestAnimationFrame(animate);
    }

    function stopMotion() {
      if (frame !== null) cancelAnimationFrame(frame);
      frame = null;
      strength = 0;
      draw();
    }

    updateLevel = (current) => {
      const peak = Math.max(0, Math.min(1, (current?.inputPeak ?? 0) / 32768));
      target = peak > 0.018 ? Math.sqrt(peak) : 0;
      lastSample = performance.now();
      if (frame !== null || target === 0 || motion.matches || document.hidden) return;
      lastDraw = lastSample;
      frame = requestAnimationFrame(animate);
    };

    const observer = new ResizeObserver(resize);
    observer.observe(canvas);
    motion.addEventListener("change", stopMotion);
    document.addEventListener("visibilitychange", stopMotion);
    resize();

    return () => {
      if (frame !== null) cancelAnimationFrame(frame);
      observer.disconnect();
      motion.removeEventListener("change", stopMotion);
      document.removeEventListener("visibilitychange", stopMotion);
    };
  });
</script>

<canvas bind:this={canvas} aria-hidden="true"></canvas>

<style>
  canvas {
    position: absolute;
    inset: 0;
    z-index: -1;
    width: 100%;
    height: 100%;
    color: var(--accent);
    pointer-events: none;
  }
</style>
