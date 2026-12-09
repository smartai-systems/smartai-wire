import { useState, useRef, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
type Candidate = { title: string; url: string; topic?: string };

export function AddFeed({
  onAdded,
  onClose,
}: {
  onAdded: (id: number, needsRefresh: boolean) => void;
  onClose: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const [address, setAddress] = useState(""),
    [candidates, setCandidates] = useState<Candidate[]>(
      [],
    ),
    [error, setError] = useState(""),
    [pending, setPending] = useState("");
  useEffect(() => {
    ref.current?.showModal();
  }, []);
  async function find() {
    setError("");
    setPending("Finding feeds…");
    setCandidates([]);
    try {
      setCandidates(await invoke("discover_feeds", { address }));
    } catch (e) {
      setError(String(e));
    } finally {
      setPending("");
    }
  }
  async function subscribe(candidate: Candidate) {
    setPending("Subscribing…");
    setError("");
    try {
      const result = candidate.topic
        ? await invoke<{ ids: number[] }>("subscribe_catalog", {
            topic: candidate.topic, url: candidate.url,
          })
        : await invoke<{ ids: number[] }>("subscribe_address", { address: candidate.url });
      onAdded(result.ids[0], !!candidate.topic);
    } catch (e) {
      setError(String(e));
    } finally {
      setPending("");
    }
  }
  return (
    <dialog
      ref={ref}
      className="sourcesDialog addDialog"
      aria-label="Add feed by URL"
      onCancel={(e) => {
        e.preventDefault();
        if (!pending) onClose();
      }}
    >
      <div className="dialogHead">
        <h2>Add feed by URL</h2>
        <button className="button" disabled={!!pending} onClick={onClose}>
          Close
        </button>
      </div>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void find();
        }}
      >
        <label htmlFor="source-address">Website or feed address</label>
        <div className="addressLine">
          <input
            id="source-address"
            aria-describedby="source-formats"
            inputMode="url"
            maxLength={8192}
            autoFocus
            autoComplete="off"
            spellCheck={false}
            value={address}
            disabled={!!pending}
            onChange={(e) => {
              setAddress(e.target.value);
              setCandidates([]);
              setError("");
            }}
            placeholder="https://example.org"
          />
          <button
            className="button primary"
            disabled={!!pending || !address.trim()}
          >
            Find feeds
          </button>
        </div>
        <small id="source-formats">RSS 0.91, 0.92 and 2.0 · Atom 1.0 · RDF/XML feeds, including RSS 1.0 and 1.1</small>
      </form>
      {pending && <p role="status">{pending}</p>}
      {error && <p role="alert">{error}</p>}
      {candidates.map((c) => (
        <div className="candidate" key={c.url}>
          <div>
            <strong>{c.title}</strong>
            <small>{c.url}</small>
            {c.topic && <small>Feed library · {c.topic}</small>}
          </div>
          <button
            disabled={!!pending}
            className="button"
            onClick={() => void subscribe(c)}
          >
            Subscribe
          </button>
        </div>
      ))}
    </dialog>
  );
}
