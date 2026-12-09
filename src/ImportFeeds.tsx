import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

type Outline = { url: string; title: string; folder: string[] };
type Channel = { url: string; title: string; folders: Set<string> };
export type ImportResult = {
  added: number;
  existing: number;
  skipped: number;
  ids: number[];
  newIds: number[];
};
type Review = {
  xml: string;
  channels: Channel[];
  skipped: number;
  repeated: number;
};

export function ImportFeeds({
  known,
  onClose,
  onImported,
}: {
  known: Set<string>;
  onClose: () => void;
  onImported: (result: ImportResult) => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null),
    picker = useRef<HTMLInputElement>(null),
    ticket = useRef(0);
  const [name, setName] = useState(""),
    [review, setReview] = useState<Review | null>(null),
    [selected, setSelected] = useState(new Set<string>()),
    [query, setQuery] = useState(""),
    [error, setError] = useState(""),
    [reading, setReading] = useState(false),
    [saving, setSaving] = useState(false);
  useEffect(() => {
    dialog.current?.showModal();
    return () => {
      ticket.current++;
    };
  }, []);
  async function parse(f: File) {
    const request = ++ticket.current;
    setName(f.name);
    setReview(null);
    setSelected(new Set());
    setQuery("");
    setError("");
    setReading(true);
    try {
      if (f.size > 8_000_000)
        throw Error("Choose an OPML file smaller than 8 MB.");
      const buffer = new Uint8Array(await f.arrayBuffer());
      const prolog = new TextDecoder("ascii").decode(buffer.subarray(0, 256));
      const declared =
        /^\s*<\?xml\s+[^?]*encoding\s*=\s*["']([^"']+)["']/i.exec(prolog)?.[1];
      const encoding =
        (buffer[0] === 255 && buffer[1] === 254) ||
        (buffer[0] === 60 && buffer[1] === 0)
          ? "utf-16le"
          : (buffer[0] === 254 && buffer[1] === 255) ||
              (buffer[0] === 0 && buffer[1] === 60)
            ? "utf-16be"
            : declared || "utf-8";
      const xml = new TextDecoder(encoding, { fatal: true }).decode(buffer);
      const [outlines, skipped] = await invoke<[Outline[], number]>(
        "preview_opml",
        { xml },
      );
      if (request !== ticket.current) return;
      const channels = new Map<string, Channel>();
      for (const o of outlines) {
        const row = channels.get(o.url) ?? {
          url: o.url,
          title: o.title,
          folders: new Set<string>(),
        };
        row.folders.add(o.folder.join(" / ") || "Unfiled");
        channels.set(o.url, row);
      }
      setReview({
        xml,
        channels: [...channels.values()],
        skipped,
        repeated: outlines.length - channels.size,
      });
      setSelected(new Set(channels.keys()));
    } catch (e) {
      if (request === ticket.current)
        setError(e instanceof Error ? e.message : String(e));
    } finally {
      if (request === ticket.current) setReading(false);
    }
  }
  async function save() {
    if (!review || !selected.size || saving) return;
    setSaving(true);
    setError("");
    try {
      const result = await invoke<ImportResult>("import_opml", {
        xml: review.xml,
        selectedUrls: [...selected],
      });
      onImported(result);
    } catch (e) {
      setError(String(e));
      setSaving(false);
    }
  }
  const visible =
    review?.channels.filter((c) =>
      [c.title, new URL(c.url).hostname, ...c.folders]
        .join(" ")
        .toLowerCase()
        .includes(query.toLowerCase().trim()),
    ) ?? [];
  function toggle(urls: string[], checked: boolean) {
    setSelected((old) => {
      const n = new Set(old);
      for (const url of urls) {
        if (checked) n.add(url);
        else n.delete(url);
      }
      return n;
    });
  }
  const existing = [...selected].filter((url) => known.has(url)).length;
  return (
    <dialog
      ref={dialog}
      className="sourcesDialog exportDialog importDialog"
      aria-label="Import OPML"
      onCancel={(e) => {
        e.preventDefault();
        if (!saving) onClose();
      }}
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault();
        const f = e.dataTransfer.files[0];
        if (!saving && f) void parse(f);
      }}
    >
      <div className="dialogHead">
        <h2>Import OPML</h2>
        <button className="button" disabled={saving} onClick={onClose}>
          Cancel
        </button>
      </div>
      <div className="importFile">
        <span>{name || "Choose or drop an OPML subscription list."}</span>
        <button
          className="button"
          disabled={saving}
          onClick={() => picker.current?.click()}
        >
          {name ? "Change file" : "Choose file…"}
        </button>
      </div>
      <input
        ref={picker}
        type="file"
        hidden
        accept=".opml,.xml,text/xml,application/xml,text/x-opml"
        aria-label="Choose OPML file"
        onChange={(e) => {
          const f = e.target.files?.[0];
          e.target.value = "";
          if (f) void parse(f);
        }}
      />
      {reading && <p role="status">Reading subscriptions…</p>}
      {error && <p role="alert">{error}</p>}
      {review && (
        <>
          <p role="status">
            Parsed {review.channels.length} unique channels.
            {review.repeated > 0 &&
              " " + review.repeated + " repeated entries combined."}
            {review.skipped > 0 &&
              " " + review.skipped + " invalid entries skipped."}{" "}
            Folder memberships are preserved.
          </p>
          <label className="importFind">
            Find channels or folders
            <input
              type="search"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              disabled={saving}
            />
          </label>
          <div className="sourceActions">
            <button
              className="button"
              disabled={saving || !visible.length}
              onClick={() =>
                toggle(
                  visible.map((c) => c.url),
                  true,
                )
              }
            >
              {query ? "Select matches" : "Select all"}
            </button>
            <button
              className="button"
              disabled={saving || !visible.length}
              onClick={() =>
                toggle(
                  visible.map((c) => c.url),
                  false,
                )
              }
            >
              {query ? "Clear matches" : "Clear all"}
            </button>
          </div>
          <div className="importRows">
            {visible.map((c) => (
              <label key={c.url}>
                <input
                  type="checkbox"
                  checked={selected.has(c.url)}
                  disabled={saving}
                  onChange={(e) => toggle([c.url], e.target.checked)}
                />
                <span>
                  <strong>{c.title}</strong>
                  <small>
                    {new URL(c.url).hostname} · {[...c.folders].join(" · ")}
                    {known.has(c.url) && " · Already subscribed"}
                  </small>
                </span>
              </label>
            ))}
            {!visible.length && <p>No matching channels.</p>}
          </div>
          <div className="exportFooter">
            <span>
              {selected.size} selected · {selected.size - existing} new ·{" "}
              {existing} existing
            </span>
            <button
              className="button primary"
              disabled={saving || !selected.size}
              onClick={() => void save()}
            >
              {saving ? "Importing…" : "Import selected"}
            </button>
          </div>
        </>
      )}
    </dialog>
  );
}
