import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export type ExportGroup = {
  path: string[];
  feeds: { name: string; url: string }[];
};
const key = (path: string[], url: string) => JSON.stringify([path, url]);

function sensitive(raw: string) {
  const u = new URL(raw);
  return !!(
    u.username ||
    u.password ||
    u.search ||
    /(?:private|token|secret|auth|key)|[a-z0-9_-]{32,}/i.test(u.pathname)
  );
}

export function buildOpml(groups: ExportGroup[], selected: Set<string>) {
  const doc = document.implementation.createDocument(null, "opml");
  const root = doc.documentElement;
  root.setAttribute("version", "2.0");
  const head = root.appendChild(doc.createElement("head"));
  head.appendChild(doc.createElement("title")).textContent =
    "SmartAI Wire subscriptions";
  const body = root.appendChild(doc.createElement("body"));
  const folders = new Map<string, Element>();
  for (const group of groups) {
    const feeds = group.feeds.filter((f) =>
      selected.has(key(group.path, f.url)),
    );
    if (!feeds.length) continue;
    let parent: Element = body;
    group.path.forEach((label, i) => {
      const id = JSON.stringify(group.path.slice(0, i + 1));
      let folder = folders.get(id);
      if (!folder) {
        folder = parent.appendChild(doc.createElement("outline"));
        folder.setAttribute("text", label);
        folders.set(id, folder);
      }
      parent = folder;
    });
    for (const feed of feeds) {
      const outline = parent.appendChild(doc.createElement("outline"));
      outline.setAttribute("type", "rss");
      outline.setAttribute("text", feed.name);
      outline.setAttribute("title", feed.name);
      outline.setAttribute("xmlUrl", feed.url);
    }
  }
  return (
    '<?xml version="1.0" encoding="UTF-8"?>\n' +
    new XMLSerializer().serializeToString(doc)
  );
}

function GroupCheck({
  labels,
  selected,
  toggle,
  name,
}: {
  labels: string[];
  selected: Set<string>;
  toggle: (keys: string[], on: boolean) => void;
  name: string;
}) {
  const ref = useRef<HTMLInputElement>(null);
  const count = labels.filter((id) => selected.has(id)).length;
  useEffect(() => {
    if (ref.current)
      ref.current.indeterminate = count > 0 && count < labels.length;
  }, [count, labels.length]);
  return (
    <label>
      <input
        ref={ref}
        type="checkbox"
        checked={count === labels.length && count > 0}
        onChange={(e) => toggle(labels, e.target.checked)}
      />{" "}
      {name}
    </label>
  );
}

export function ExportFeeds({
  groups,
  initialGroup,
  onClose,
  onSaved,
}: {
  groups: ExportGroup[];
  initialGroup?: string;
  onClose: () => void;
  onSaved: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const [selected, setSelected] = useState(
    () =>
      new Set(
        groups
          .filter((g) => !initialGroup || g.path[0] === initialGroup)
          .flatMap((g) => g.feeds.map((f) => key(g.path, f.url))),
      ),
  );
  const [allow, setAllow] = useState(false),
    [saving, setSaving] = useState(false),
    [error, setError] = useState("");
  useEffect(() => {
    ref.current?.showModal();
  }, []);
  const selectedUrls = useMemo(
    () =>
      new Set(
        groups.flatMap((g) =>
          g.feeds
            .filter((f) => selected.has(key(g.path, f.url)))
            .map((f) => f.url),
        ),
      ),
    [selected, groups],
  );
  const privateCount = [...selectedUrls].filter(sensitive).length;
  function toggle(keys: string[], on: boolean) {
    setAllow(false);
    setSelected((old) => {
      const n = new Set(old);
      for (const k of keys)
        if (on) n.add(k);
        else n.delete(k);
      return n;
    });
  }
  async function save() {
    setSaving(true);
    setError("");
    try {
      if (
        await invoke<boolean>("save_opml", { xml: buildOpml(groups, selected) })
      ) {
        onSaved();
        onClose();
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }
  return (
    <dialog
      ref={ref}
      className="sourcesDialog exportDialog"
      aria-label="Export feeds"
      onCancel={(e) => {
        e.preventDefault();
        if (!saving) onClose();
      }}
    >
      <div className="dialogHead">
        <h2>Export feeds</h2>
        <button className="button" disabled={saving} onClick={onClose}>
          Close
        </button>
      </div>
      <p>Choose channels and folders for your OPML subscription list.</p>
      <div className="exportAll">
        <GroupCheck
          labels={groups.flatMap((g) => g.feeds.map((f) => key(g.path, f.url)))}
          selected={selected}
          toggle={toggle}
          name="Select all channels"
        />
      </div>
      <div className="exportGroups">
        {groups.map((g) => (
          <div key={JSON.stringify(g.path)} className="exportGroup">
            <GroupCheck
              labels={g.feeds.map((f) => key(g.path, f.url))}
              name={g.path.join(" / ") || "Unfiled"}
              selected={selected}
              toggle={toggle}
            />
            <details open={groups.length === 1 || g.path[0] === initialGroup}>
              <summary>{g.feeds.length} channels</summary>
              {g.feeds.map((f) => (
                <label key={f.url}>
                  <input
                    type="checkbox"
                    checked={selected.has(key(g.path, f.url))}
                    onChange={(e) =>
                      toggle([key(g.path, f.url)], e.target.checked)
                    }
                  />{" "}
                  {f.name}
                  {sensitive(f.url) && " · Review before sharing"}
                </label>
              ))}
            </details>
          </div>
        ))}
      </div>
      {privateCount > 0 && (
        <label className="privateFeeds">
          <input
            type="checkbox"
            checked={allow}
            onChange={(e) => setAllow(e.target.checked)}
          />{" "}
          Include {privateCount} selected address(es) that may contain private
          access information. Anyone with the file can read the full URLs.
        </label>
      )}
      {error && <p role="alert">{error}</p>}
      <div className="exportFooter">
        <span>{selectedUrls.size} unique channels</span>
        <button
          className="button primary"
          disabled={saving || !selectedUrls.size || (!!privateCount && !allow)}
          onClick={() => void save()}
        >
          Save OPML…
        </button>
      </div>
    </dialog>
  );
}
