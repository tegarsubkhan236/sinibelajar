// Word-by-word captions: splits what is said in a scene into short pieces of one or two words
// and gives each piece its frames. Fish Audio gives no word timings, so the time of each piece
// is estimated from its length inside the span where the text is spoken.

const MAX_KATA = 2;
const MAX_HURUF = 16;
const JEDA = 4; // extra weight after a comma or full stop: the voice pauses there
const MIN_FRAME = 5;

/**
 * spans: [{ text, from, to }] in frames from the scene start (one span for a plain narration,
 * one per spoken line in a conversation). Returns [{ teks, from, to }] with no gaps inside a span.
 */
export function potongTeks(spans) {
  const hasil = [];
  for (const span of spans ?? []) {
    const from = Math.max(0, Math.round(span.from));
    const to = Math.max(from, Math.round(span.to));
    const kata = String(span.text ?? "")
      .replace(/\s+/g, " ")
      .trim()
      .split(" ")
      .filter(Boolean);
    if (kata.length === 0 || to - from < 1) continue;

    const potongan = [];
    let kini = [];
    const tutup = () => {
      if (kini.length > 0) potongan.push(kini.join(" "));
      kini = [];
    };
    for (const k of kata) {
      const calon = [...kini, k].join(" ");
      if (kini.length > 0 && (kini.length >= MAX_KATA || calon.length > MAX_HURUF)) tutup();
      kini.push(k);
      if (/[.,!?;:]$/.test(k)) tutup();
    }
    tutup();

    const bobot = potongan.map((p) => p.length + 2 + (/[.,!?;:]$/.test(p) ? JEDA : 0));
    const total = bobot.reduce((a, b) => a + b, 0);
    const panjang = to - from;
    let jalan = 0;
    potongan.forEach((teks, i) => {
      const a = from + Math.round((panjang * jalan) / total);
      jalan += bobot[i];
      const b = i === potongan.length - 1 ? to : from + Math.round((panjang * jalan) / total);
      hasil.push({ teks, from: a, to: Math.max(b, Math.min(a + MIN_FRAME, to)) });
    });
  }
  // A piece never runs into the next one.
  for (let i = 0; i < hasil.length - 1; i++) {
    if (hasil[i].to > hasil[i + 1].from) hasil[i].to = hasil[i + 1].from;
  }
  return hasil.filter((p) => p.to > p.from);
}
