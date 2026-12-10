<script lang="ts">
  import type { SettingsSectionId } from "$lib/features/settings/navigation";
  import type { AppSection } from "$lib/types/app-shell";

  export let name: AppSection | SettingsSectionId;
  export let selected: boolean;
  export let size = 16;

  const gear = "M9.6 3h4.8l.6 2.3 1.5.9 2.3-.6 2.4 4.1-1.7 1.7v1.2l1.7 1.7-2.4 4.1-2.3-.6-1.5.9-.6 2.3H9.6L9 18.7l-1.5-.9-2.3.6-2.4-4.1 1.7-1.7v-1.2L2.8 9.7l2.4-4.1 2.3.6L9 5.3Z";
  const gearCenter = "M15 12a3 3 0 1 0-6 0 3 3 0 0 0 6 0Z";

  const icons: Record<typeof name, { outline: string; filled: string }> = {
    recording: {
      outline: "M9 5a3 3 0 0 1 6 0v6a3 3 0 0 1-6 0ZM5 10v1a7 7 0 0 0 14 0v-1M12 18v4M9 22h6",
      filled: "M8 5a4 4 0 1 1 8 0v6a4 4 0 1 1-8 0ZM4 10a1 1 0 1 1 2 0v1a6 6 0 1 0 12 0v-1a1 1 0 1 1 2 0v1a8 8 0 0 1-7 7.94V21h2a1 1 0 1 1 0 2H9a1 1 0 1 1 0-2h2v-2.06A8 8 0 0 1 4 11Z"
    },
    history: {
      outline: "M3 12a9 9 0 1 1 2.64 6.36M3 6v6h6M12 7.5V12l3.5 2",
      filled: "M4.4 5.5a10 10 0 1 1 .53 13.57 1.2 1.2 0 0 1 1.7-1.7A7.6 7.6 0 1 0 4.77 9.65H8.5a1.2 1.2 0 1 1 0 2.4H3.2A1.2 1.2 0 0 1 2 10.85V5.5a1.2 1.2 0 0 1 2.4 0ZM12 6.5a1.1 1.1 0 0 1 1.1 1.1v3.8l3 1.7a1.1 1.1 0 0 1-1.1 1.9l-3.6-2.1a1.1 1.1 0 0 1-.5-.9V7.6A1.1 1.1 0 0 1 12 6.5Z"
    },
    settings: {
      outline: `${gear} ${gearCenter}`,
      filled: `${gear} ${gearCenter}`
    },
    transcription: {
      outline: "M7 3h7l4 4v12a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2ZM14 3v5h4M8.5 12h6M8.5 16h6",
      filled: "M7 2h7l5 5v12a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3V5a3 3 0 0 1 3-3ZM13 4v5h4ZM8 11h7v1.9H8ZM8 15h7v1.9H8Z"
    },
    "audio-input": {
      outline: "M4 9h3l5-4v14l-5-4H4ZM15 9a4 4 0 0 1 0 6M18 6a8 8 0 0 1 0 12",
      filled: "M3 9a1 1 0 0 1 1-1h3l4.4-3.5A1 1 0 0 1 13 5.3v13.4a1 1 0 0 1-1.6.8L7 16H4a1 1 0 0 1-1-1ZM15.9 8.2a5 5 0 0 1 0 7.6l-1.3-1.5a3 3 0 0 0 0-4.6ZM18.6 5.2a9 9 0 0 1 0 13.6l-1.3-1.5a7 7 0 0 0 0-10.6Z"
    },
    appearance: {
      outline: "M16 12a4 4 0 1 0-8 0 4 4 0 0 0 8 0ZM12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.4 1.4m11.2 11.2L19 19M5 19l1.4-1.4M17.6 6.4 19 5",
      filled: "M12 6.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11ZM11 2h2v3h-2Zm0 17h2v3h-2ZM2 11h3v2H2Zm17 0h3v2h-3ZM4.3 5.7l1.4-1.4 2.1 2.1-1.4 1.4Zm11.9 11.9 1.4-1.4 2.1 2.1-1.4 1.4ZM4.3 18.3l2.1-2.1 1.4 1.4-2.1 2.1ZM16.2 6.4l2.1-2.1 1.4 1.4-2.1 2.1Z"
    },
    preferences: {
      outline: "M3 6h4m4 0h10M3 12h10m4 0h4M3 18h4m4 0h10M11 6a2 2 0 1 0-4 0 2 2 0 0 0 4 0ZM17 12a2 2 0 1 0-4 0 2 2 0 0 0 4 0ZM11 18a2 2 0 1 0-4 0 2 2 0 0 0 4 0Z",
      filled: "M3 5h3.2a3 3 0 0 1 5.6 0H21v2h-9.2a3 3 0 0 1-5.6 0H3ZM3 11h9.2a3 3 0 0 1 5.6 0H21v2h-3.2a3 3 0 0 1-5.6 0H3ZM3 17h3.2a3 3 0 0 1 5.6 0H21v2h-9.2a3 3 0 0 1-5.6 0H3Z"
    },
    shortcuts: {
      outline: "M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2ZM7 9h.1m4.9 0h.1m4.9 0h.1M7 12h.1m4.9 0h.1m4.9 0h.1M8 15h8",
      filled: "M5 4h14a3 3 0 0 1 3 3v10a3 3 0 0 1-3 3H5a3 3 0 0 1-3-3V7a3 3 0 0 1 3-3Zm1 4v2h2V8Zm5 0v2h2V8Zm5 0v2h2V8ZM6 11v2h2v-2Zm5 0v2h2v-2Zm5 0v2h2v-2Zm-8 4v2h8v-2Z"
    },
    diagnostics: {
      outline: "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2ZM6 13h3l2-4 3 6 1-2h3",
      filled: "M5 3h14a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H5a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3Zm1 9v2h3.6l1.4-2.8 3 6 1.6-3.2H18v-2h-3.6l-.4.8-3-6L8.4 12Z"
    }
  };
</script>

<svg width={size} height={size} viewBox="0 0 24 24"
  fill={selected ? "currentColor" : "none"} fill-rule="evenodd"
  stroke={selected ? "none" : "currentColor"} stroke-width="1.65"
  stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d={selected ? icons[name].filled : icons[name].outline} />
</svg>
