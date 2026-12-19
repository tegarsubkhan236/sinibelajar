// Dev-only stand-in for the Tauri shell, so the UI can be opened and screenshotted in a plain
// browser: `npm run dev`, then http://localhost:1420/?mock=full&view=project
// Loaded from main.tsx only when `import.meta.env.DEV` and `?mock=` is present.
import type {
  ChannelReport,
  Project,
  ProjectView,
  Scene,
  SongFile,
  Step,
  StepStatus,
  Workspace,
} from "../api";
import type { View } from "../App";

export type Scenario = "full" | "empty" | "offline";

const ORDER: Step[] = ["narration", "cast", "audio", "video", "combine", "caption", "upload"];

const LONG_WS = "Pelajaran Ilmu Pengetahuan Alam dan Sosial Terpadu untuk Kelas Tujuh Semester Dua";
const LONG_PROJECT =
  "Bagaimana proses terjadinya hujan asam dan dampaknya bagi ekosistem perairan di Indonesia";

function ws(id: string, name: string): Workspace {
  return {
    id,
    name,
    narration_rules: "Tulis narasi santai.",
    visual_rules: "",
    caption_rules: "",
    language: "Indonesia",
    aspect: "16:9",
    voice_id: "",
    dialogue: id === "ws1",
  };
}

function proj(id: string, name: string, statuses: StepStatus[], errors: Partial<Record<Step, string>> = {}): Project {
  const steps = {} as Project["steps"];
  ORDER.forEach((s, i) => {
    steps[s] = { status: statuses[i] ?? "empty", error: errors[s] ?? null };
  });
  return {
    id,
    name,
    prompt: "Jelaskan " + name.toLowerCase(),
    narration_style: "biasa",
    steps,
    fallback_scenes: [],
    for_kids: false,
    narration_for_kids: null,
    caption_for_kids: null,
  };
}

const D: StepStatus = "done";
const S: StepStatus = "stale";

const WORKSPACES = [
  ws("ws1", "IPA SMP"),
  ws("ws2", LONG_WS),
  ws("ws3", "Sejarah SMA"),
];

const PROJECTS: Record<string, Project[]> = {
  ws1: [proj("p1", "Siklus air", [D, D, D, S]), proj("p2", "Fotosintesis", [D, D, D, D, D, D, D])],
  ws2: [
    proj("p3", LONG_PROJECT, [D, D, D, D, D, D]),
    proj("p4", "Rantai makanan", [D, D, D], { video: "Claude gagal membuat adegan 2." }),
  ],
  ws3: [proj("p5", "Perang Diponegoro", [D])],
};

const CHANNEL: ChannelReport = {
  fetched_at: 1_765_800_000,
  rows: [
    {
      workspace: "ws1",
      workspace_name: "IPA SMP",
      project: "p2",
      project_name: "Fotosintesis",
      video_id: "v1",
      url: "https://youtu.be/v1",
      title: "Cara tumbuhan membuat makanannya sendiri",
      uploaded_at: 1_765_000_000,
      publish_at: null,
      stats: { views: 12480, likes: 640, comments: 31, privacy: "public" },
      missing: false,
      made_for_kids: false,
    },
    {
      workspace: "ws3",
      workspace_name: "Sejarah SMA",
      project: "p5",
      project_name: "Perang Diponegoro",
      video_id: "v2",
      url: "https://youtu.be/v2",
      title: "Perang Diponegoro dalam tiga menit",
      uploaded_at: 1_765_400_000,
      publish_at: null,
      stats: { views: 3120, likes: 190, comments: 8, privacy: "unlisted" },
      missing: false,
      made_for_kids: true,
    },
  ],
};

/** Kids projects are songs; the mock keeps an uploaded song per project. */
const SONGS: Record<string, SongFile> = {};

const SONG_SCENES: Scene[] = [
  {
    title: "Bait 1",
    narration: "Satu, dua, tiga, jari kecil bangun\nEmpat, lima, enam, ayo kita hitung",
    visual: "Jari-jari kecil muncul satu per satu.",
    lines: [
      { speaker: "Narator", text: "Satu, dua, tiga, jari kecil bangun" },
      { speaker: "Narator", text: "Empat, lima, enam, ayo kita hitung" },
    ],
    sung: true,
  },
  {
    title: "Reff",
    narration: "Ayo berhitung, ayo berhitung",
    visual: "Angka berwarna melompat.",
    lines: [{ speaker: "Narator", text: "Ayo berhitung, ayo berhitung" }],
    sung: true,
  },
];

function songView(p: Project): ProjectView["song"] {
  if (!p.for_kids || p.steps.narration.status === "empty") return null;
  return {
    title: "Ayo Berhitung",
    style: "Cheerful Indonesian children's song, bright female singer, ukulele, glockenspiel, 112 BPM",
    lyrics: "[Verse 1]\nSatu, dua, tiga, jari kecil bangun\nEmpat, lima, enam, ayo kita hitung\n\n[Chorus]\nAyo berhitung, ayo berhitung",
    site: "https://www.aisongmaker.io/id/tools/lyrics-to-song",
    upload: SONGS[p.id] ?? null,
    outdated: false,
  };
}

function view(p: Project): ProjectView {
  const allDone = ORDER.every((s) => p.steps[s].status === "done");
  const song = songView(p);
  return {
    project: p,
    song,
    scenes: song ? SONG_SCENES : [
      {
        title: "Awan terbentuk",
        narration: "Raka: Kenapa awan bisa ada?\nSari: Uap air naik dan mendingin.",
        visual: "Awan putih bertambah.",
        lines: [
          { speaker: "Raka", text: "Kenapa awan bisa ada?" },
          { speaker: "Sari", text: "Uap air naik dan mendingin." },
        ],
      },
      { title: "Hujan turun", narration: "Titik air berat jatuh ke bumi.", visual: "Hujan di atas bukit." },
      { title: "Kembali ke laut", narration: "Air mengalir lalu menguap lagi.", visual: "Sungai menuju laut." },
    ],
    audio:
      p.steps.audio.status === "empty"
        ? []
        : [
            { file: "a.mp3", duration_secs: 18.2 },
            { file: "b.mp3", duration_secs: 23.4 },
            { file: "c.mp3", duration_secs: 30.1 },
          ],
    dir: "C:/mock/" + p.id,
    video_version: p.steps.video.status === "empty" ? null : 1,
    final_version: allDone ? 1 : null,
    thumbnail_version: null,
    thumbnail: {
      sumber: p.steps.caption.status === "done" ? "adegan" : null,
      teks: p.steps.caption.status === "done" ? "Kenapa Hujan Turun?" : "",
      sorot: p.steps.caption.status === "done" ? "Hujan" : null,
      teks_pengguna: false,
      catatan: null,
      ada_adegan: p.steps.caption.status === "done",
      sendiri: false,
      lebar: 1920,
      tinggi: 1080,
    },
    upload_updates: false,
    caption:
      p.steps.caption.status === "empty"
        ? null
        : {
            chosen: 0,
            options: [
              {
                style: "Rasa ingin tahu",
                title: "Cara kerja " + p.name,
                hook: "Pernah bertanya-tanya?",
                description: "Penjelasan singkat untuk pelajar.",
                hashtags: ["#BelajarIPA"],
              },
            ],
          },
    upload_options: { privacy: "private", publish_at: null, synthetic: true },
    youtube_video: null,
    cast: {
      roles: [
        { speaker: "Raka", actor_id: "raka" },
        { speaker: "Sari", actor_id: "sari" },
      ],
      notes: ["Pilih suara untuk: Sari"],
    },
  };
}

const EXPRESSION_LABELS = ["Biasa", "Senang", "Kaget", "Serius", "Sedih"];

function mockPictures(name: string) {
  const slots = [{ slot: "sheet", label: "Lembar karakter (acuan)", optional: true }];
  for (const label of EXPRESSION_LABELS) {
    const key = label.toLowerCase();
    slots.push({ slot: key, label: `${label}, mulut tertutup`, optional: false });
    slots.push({ slot: `${key}-bicara`, label: `${label}, mulut terbuka`, optional: true });
  }
  return slots.map((s) => ({
    ...s,
    prompt: `Modern Japanese TV anime style. Character: ${name}. ${s.label}. Background: flat pure green (#00FF00).`,
    path: null,
    version: null,
  }));
}

const PICTURES = {
  uploaded: false,
  negative_prompt: "text, watermark, logo, signature, multiple characters",
  picture_notes: [] as string[],
};

const ACTORS = [
  {
    actor: { id: "raka", name: "Raka", appearance: "remaja, rambut ikal, jaket hijau", personality: "penasaran", voice_id: "v1", voice_title: "Raka muda" },
    still: null,
    still_version: null,
    ...PICTURES,
    pictures: mockPictures("Raka"),
  },
  {
    actor: { id: "sari", name: "Sari", appearance: "guru muda, kerudung biru", personality: "sabar", voice_id: "", voice_title: "" },
    still: null,
    still_version: null,
    ...PICTURES,
    pictures: mockPictures("Sari"),
  },
];

export function installMock(scenario: Scenario): void {
  const callbacks = new Map<number, (e: unknown) => void>();
  const listeners = new Map<string, number[]>();
  let nextId = 1;

  const w = window as unknown as Record<string, unknown>;
  w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => undefined };

  w.__mockEmit = (event: string, payload: unknown) => {
    for (const id of listeners.get(event) ?? []) callbacks.get(id)?.({ event, id, payload });
  };

  const tools = [
    { name: "claude", ok: true, hint: "" },
    { name: "node", ok: true, hint: "" },
    { name: "ffmpeg", ok: scenario !== "empty", hint: "Pasang ffmpeg dan tambahkan ke PATH." },
    { name: "ffprobe", ok: true, hint: "" },
    { name: "renderer", ok: true, hint: "" },
  ];

  function handle(cmd: string, args: Record<string, unknown>): unknown {
    switch (cmd) {
      case "plugin:event|listen": {
        const ev = args.event as string;
        const id = args.handler as number;
        listeners.set(ev, [...(listeners.get(ev) ?? []), id]);
        return id;
      }
      case "plugin:event|unlisten":
        return null;
      case "list_workspaces":
        return scenario === "empty" ? [] : WORKSPACES;
      case "list_projects":
        return PROJECTS[args.workspace as string] ?? [];
      case "get_project": {
        const found = (PROJECTS[args.workspace as string] ?? []).find((p) => p.id === args.project);
        if (!found) throw "Project tidak ditemukan";
        return view(found);
      }
      case "list_channel_videos":
      case "refresh_channel_videos":
        if (scenario === "offline") throw "Tidak bisa terhubung ke YouTube. Periksa internet Anda.";
        return scenario === "empty" ? { fetched_at: null, rows: [] } : CHANNEL;
      case "get_learning":
        return { enabled: true, measured: 2, needed: 3, examples: [], kids_measured: 1, kids_examples: [] };
      case "upload_song":
      case "save_song_timing": {
        const found = (PROJECTS[args.workspace as string] ?? []).find((p) => p.id === args.project);
        if (!found) throw "Project tidak ditemukan";
        SONGS[found.id] =
          cmd === "upload_song"
            ? { file: "lagu.mp3", duration_secs: 64, lyrics: "abc", starts: [5.1, 33], end_secs: 61, estimated: true }
            : { ...SONGS[found.id], starts: args.starts as number[], end_secs: args.end as number, estimated: false };
        if (found.steps.audio.status === "done") found.steps.audio.status = "stale";
        return view(found);
      }
      case "set_project_audience": {
        const found = (PROJECTS[args.workspace as string] ?? []).find((p) => p.id === args.project);
        if (!found) throw "Project tidak ditemukan";
        found.for_kids = args.forKids as boolean;
        return view(found);
      }
      case "check_tools":
        return tools;
      case "get_youtube_status":
        return {
          has_client: scenario === "full",
          client_id: "",
          connected: scenario === "full",
          channel: scenario === "full" ? { id: "c1", title: "Belajar Bareng" } : null,
        };
      case "get_settings":
        return {
          tts_model: "s1",
          claude_model: "",
          learn_from_channel: true,
          claude_reads_skills: true,
          has_fish_key: true,
        };
      case "list_voices":
        return { voices: [], has_more: false };
      case "list_actors":
      case "save_actor":
      case "delete_actor":
      case "redraw_actor":
      case "upload_actor_picture":
        return ACTORS;
      case "set_thumbnail_text":
      case "redesign_thumbnail":
      case "upload_thumbnail":
      case "remove_own_thumbnail":
      case "set_cast_role": {
        const found = (PROJECTS[args.workspace as string] ?? []).find((p) => p.id === args.project);
        if (!found) throw "Project tidak ditemukan";
        return view(found);
      }
      case "set_narration_style": {
        const found = (PROJECTS[args.workspace as string] ?? []).find((p) => p.id === args.project);
        if (!found) throw "Project tidak ditemukan";
        found.narration_style = args.style as Project["narration_style"];
        return view(found);
      }
      case "delete_workspace":
      case "delete_project":
        return null;
      case "save_workspace":
        return { ...(args.workspace as Workspace), id: "ws-new" };
      default:
        console.warn("[mock] perintah tidak ditiru:", cmd, args);
        return null;
    }
  }

  w.__TAURI_INTERNALS__ = {
    invoke: async (cmd: string, args: Record<string, unknown> = {}) => handle(cmd, args),
    transformCallback: (cb: (e: unknown) => void) => {
      const id = nextId++;
      callbacks.set(id, cb);
      return id;
    },
    unregisterCallback: (id: number) => callbacks.delete(id),
    convertFileSrc: (path: string) => "mock-asset://" + path,
  };

  // ?job=1 simulates a running video step on project p1 so the topbar chip and the
  // running stepper state can be seen.
  if (new URLSearchParams(location.search).has("job")) {
    setTimeout(() => {
      (w.__mockEmit as (e: string, p: unknown) => void)("job-progress", {
        workspace: "ws1",
        project: "p1",
        step: "video",
        value: 0.6,
        message: "Membuat adegan 3 dari 5",
      });
    }, 400);
  }
}

export function devRoute(): View | null {
  switch (new URLSearchParams(location.search).get("view")) {
    case "library":
      return { page: "library" };
    case "channel":
      return { page: "channel" };
    case "workspace":
      return { page: "workspace", ws: new URLSearchParams(location.search).get("ws") ?? "ws1" };
    case "project": {
      const p = new URLSearchParams(location.search).get("p") ?? "p1";
      const owner = Object.keys(PROJECTS).find((id) => PROJECTS[id].some((x) => x.id === p));
      return { page: "project", ws: owner ?? "ws1", project: p };
    }
    default:
      return null;
  }
}
