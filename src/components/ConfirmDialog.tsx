import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";

export interface ConfirmOptions {
  title: string;
  /** What will happen, in a sentence or two. */
  message: ReactNode;
  /** Label of the button that goes ahead, e.g. "Hapus project". */
  confirmLabel: string;
  /** The step deletes something: the button is red. */
  danger?: boolean;
}

interface Asking extends ConfirmOptions {
  answer: (yes: boolean) => void;
}

/**
 * The app's own confirm box, in place of the browser's `window.confirm`.
 * `const [confirm, dialog] = useConfirm();` then render `{dialog}` and `if (!(await confirm({...}))) return;`.
 */
export function useConfirm(): [(options: ConfirmOptions) => Promise<boolean>, ReactNode] {
  const [asking, setAsking] = useState<Asking | null>(null);
  const confirm = useCallback(
    (options: ConfirmOptions) =>
      new Promise<boolean>((resolve) => {
        setAsking({
          ...options,
          answer: (yes) => {
            setAsking(null);
            resolve(yes);
          },
        });
      }),
    [],
  );
  return [confirm, asking ? <ConfirmDialog {...asking} /> : null];
}

function ConfirmDialog({ title, message, confirmLabel, danger, answer }: Asking) {
  const ref = useRef<HTMLDialogElement>(null);
  const done = useRef(false);

  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
  }, []);

  const finish = (yes: boolean) => {
    if (done.current) return;
    done.current = true;
    ref.current?.close();
    answer(yes);
  };

  return (
    <dialog
      ref={ref}
      className="dialog dialog-confirm"
      aria-labelledby="confirm-title"
      // Esc closes the dialog: that is a "no".
      onClose={() => finish(false)}
      onClick={(e) => {
        // A click on the dark area around the box is a "no" too.
        if (e.target === ref.current) finish(false);
      }}
    >
      <h2 id="confirm-title">{title}</h2>
      <div className="confirm-message">{message}</div>
      <div className="dialog-actions">
        <button type="button" className="btn" autoFocus onClick={() => finish(false)}>
          Batal
        </button>
        <button
          type="button"
          className={`btn ${danger ? "btn-danger" : "btn-primary"}`}
          onClick={() => finish(true)}
        >
          {confirmLabel}
        </button>
      </div>
    </dialog>
  );
}
