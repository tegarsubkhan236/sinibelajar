import { useEffect, useRef, useState } from "react";
import type { AnimationItem } from "lottie-web";
import { api } from "../api";

/** Plays a library asset, or a Lottie JSON text, in a small square. */
export function LottiePreview({ id, json, size = 120 }: { id?: string; json?: string; size?: number }) {
  const box = useRef<HTMLDivElement>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let anim: AnimationItem | null = null;
    let stopped = false;
    setError(null);
    const load = json !== undefined ? Promise.resolve(json) : id ? api.previewLottieAsset(id) : Promise.resolve("");
    // The light player has no expression support (the library refuses such files anyway)
    // and is loaded only when a preview is shown.
    Promise.all([load, import("lottie-web/build/player/lottie_light")])
      .then(([text, { default: lottie }]) => {
        if (stopped || !box.current || !text) return;
        anim = lottie.loadAnimation({
          container: box.current,
          renderer: "svg",
          loop: true,
          autoplay: true,
          animationData: JSON.parse(text),
        });
      })
      .catch(() => {
        if (!stopped) setError("Pratinjau tidak bisa diputar");
      });
    return () => {
      stopped = true;
      anim?.destroy();
    };
  }, [id, json]);

  return (
    <div className="lottie-preview" style={{ width: size, height: size }}>
      {error ? <small className="muted">{error}</small> : <div ref={box} className="lottie-box" />}
    </div>
  );
}
