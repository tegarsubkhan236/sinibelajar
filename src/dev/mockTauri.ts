// Dev-only stand-in for the Tauri shell, so the UI can be opened and screenshotted in a plain
// browser: `npm run dev`, then http://localhost:1420/?mock=full&view=project
// Loaded from main.tsx only when `import.meta.env.DEV` and `?mock=` is present.
import type {
  ChannelReport,
  Project,
  ProjectView,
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
    animation_style: "notebook",
    video_engine: "remotion",
    lemo_style: "",
    dialogue: id === "ws1",
  };
}

function proj(id: string, name: string, statuses: StepStatus[], errors: Partial<Record<Step, string>> = {}): Project {
  const steps = {} as Project["steps"];
  ORDER.forEach((s, i) => {
    steps[s] = { status: statuses[i] ?? "empty", error: errors[s] ?? null };
  });
  return { id, name, prompt: "Jelaskan " + name.toLowerCase(), steps, fallback_scenes: [] };
}

const D: StepStatus = "done";
const S: StepStatus = "stale";

// Same animation as renderer/fixtures/lottie-dot.json.
const MOCK_LOTTIE = {"v": "5.7.4", "fr": 30, "ip": 0, "op": 60, "w": 200, "h": 200, "nm": "lottie-dot", "ddd": 0, "assets": [], "layers": [{"ddd": 0, "ind": 1, "ty": 4, "nm": "dot", "sr": 1, "ip": 0, "op": 60, "st": 0, "bm": 0, "ks": {"o": {"a": 0, "k": 100}, "r": {"a": 0, "k": 0}, "p": {"a": 1, "k": [{"t": 0, "s": [50, 100, 0], "i": {"x": [0.5], "y": [1]}, "o": {"x": [0.5], "y": [0]}}, {"t": 30, "s": [150, 100, 0], "i": {"x": [0.5], "y": [1]}, "o": {"x": [0.5], "y": [0]}}, {"t": 60, "s": [50, 100, 0]}]}, "a": {"a": 0, "k": [0, 0, 0]}, "s": {"a": 0, "k": [100, 100, 100]}}, "shapes": [{"ty": "gr", "nm": "g", "it": [{"ty": "el", "nm": "e", "d": 1, "p": {"a": 0, "k": [0, 0]}, "s": {"a": 0, "k": [60, 60]}}, {"ty": "fl", "nm": "f", "c": {"a": 0, "k": [0.16, 0.45, 0.95, 1]}, "o": {"a": 0, "k": 100}, "r": 1}, {"ty": "tr", "p": {"a": 0, "k": [0, 0]}, "a": {"a": 0, "k": [0, 0]}, "s": {"a": 0, "k": [100, 100]}, "r": {"a": 0, "k": 0}, "o": {"a": 0, "k": 100}}]}]}]};

const LOTTIE_ASSETS = [
  {
    id: "a1b2c3d4e5f6",
    title: "Titik biru",
    description: "",
    tags: ["dot", "titik"],
    width: 200,
    height: 200,
    fps: 30,
    frames: 60,
    loops: true,
    has_background: false,
    source: "file",
    source_id: null,
    source_url: "",
    author: "",
    licence: "own",
    licence_note: "",
    imported_at: "2026-12-16T10:00:00Z",
    bytes: 1200,
  },
];

const WORKSPACES = [
  ws("ws1", "IPA SMP"),
  ws("ws2", LONG_WS),
  { ...ws("ws3", "Sejarah SMA"), video_engine: "lemo" as const, lemo_style: "chalkboard" },
];

const LEMO_STYLES = [
  ["art-deco", "Art Deco", "Graphic & Type"],
  ["ascii-crt", "ASCII CRT", "Graphic & Type"],
  ["bauhaus-shapes", "Bauhaus Shapes", "Graphic & Type"],
  ["blueprint", "Blueprint", "Diagram & Explainer"],
  ["brick-toy", "Brick Toy", "3D & Miniature"],
  ["briefing-board", "Briefing Board", "Diagram & Explainer"],
  ["caption-news", "Caption News", "Edit & Documentary"],
  ["cel-anime-80s", "80s Cel Anime", "Cartoons"],
  ["chalkboard", "Chalkboard", "Diagram & Explainer"],
  ["circuit-board", "Circuit Board", "Diagram & Explainer"],
  ["city-symphony", "City Symphony", "Edit & Documentary"],
  ["swiss-motion", "Swiss Motion Graphics", "Graphic & Type"],
].map(([slug, name, category]) => ({ slug, name, category }));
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
    },
  ],
};

function view(p: Project): ProjectView {
  const allDone = ORDER.every((s) => p.steps[s].status === "done");
  return {
    project: p,
    scenes: [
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
    video_engine: PROJECTS.ws3.some((x) => x.id === p.id) ? "lemo" : "remotion",
    lemo_run: null,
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
        return { enabled: true, measured: 2, needed: 3, examples: [] };
      case "check_tools":
        return tools;
      case "get_youtube_status":
        return {
          has_client: scenario === "full",
          client_id: "",
          connected: scenario === "full",
          channel: scenario === "full" ? { id: "c1", title: "Belajar Bareng" } : null,
        };
      case "lottiefiles_status":
        return { connected: scenario === "full" };
      case "connect_lottiefiles":
        return { connected: true };
      case "disconnect_lottiefiles":
        return { connected: false };
      case "search_lottie":
        if (scenario !== "full") throw "LottieFiles belum terhubung";
        return [
          {
            source_id: "101",
            name: "Growing plant",
            json_url: "https://lottie.host/mock/plant.json",
            page_url: "https://lottiefiles.com/free-animation/growing-plant",
            author: "ani",
            in_library: null,
          },
        ];
      case "list_lottie_assets":
        return scenario === "empty" ? [] : LOTTIE_ASSETS;
      case "add_lottie_from_search":
      case "import_lottie_asset":
      case "update_lottie_asset":
        return LOTTIE_ASSETS[0];
      case "remove_lottie_asset":
        return null;
      case "preview_lottie_asset":
        return JSON.stringify(MOCK_LOTTIE);
      case "get_settings":
        return {
          tts_model: "s1",
          claude_model: "",
          learn_from_channel: true,
          claude_reads_skills: true,
          lemo_budget_usd: 10,
          lemo_consent: false,
          has_fish_key: true,
          gemini_image_model: "gemini-nano-banana-2.1",
          has_gemini_key: false,
        };
      case "list_styles":
        return [{ id: "notebook", name: "Buku tulis", summary: "Garis buku dan coretan." }];
      case "list_lemo_styles":
        return LEMO_STYLES;
      case "get_lemo_status":
        return { tools: [], library: "missing", deps: false, ready: false, home: "" };
      case "list_voices":
        return { voices: [], has_more: false };
      case "list_actors":
      case "save_actor":
      case "delete_actor":
      case "redraw_actor":
      case "upload_actor_picture":
        return ACTORS;
      case "set_cast_role": {
        const found = (PROJECTS[args.workspace as string] ?? []).find((p) => p.id === args.project);
        if (!found) throw "Project tidak ditemukan";
        return view(found);
      }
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
    case "assets":
      return { page: "assets" };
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
