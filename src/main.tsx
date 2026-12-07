import React, {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowDownToLine,
  ArrowUpRight,
  BookOpen,
  Bookmark,
  ChevronDown,
  ChevronRight,
  Circle,
  CircleCheck,
  CircleDot,
  Database,
  Folder,
  Inbox,
  Layers,
  LibraryBig,
  ListFilter,
  LoaderCircle,
  Newspaper,
  Pin,
  Plus,
  RefreshCw,
  Rss,
  Search,
  Settings2,
  WifiOff,
  X,
} from "lucide-react";
import "./wire.css";
import { FeedLibrary } from "./FeedLibrary";
import { SemanticSearch, type SearchHit } from "./SemanticSearch";
import "./semantic.css";
import { FrontPage } from "./FrontPage";
import "./front-page.css";

type Feed = {
  pinned: boolean;
  id: number;
  url: string;
  name: string;
  edition: boolean;
  enabled: boolean;
  folders: string[][];
  checked: number | null;
  error: string | null;
  editionAt: number | null;
  unread: number;
};
type Library = { feeds: Feed[]; all: number; unread: number; saved: number };
type Card = {
  id: number;
  title: string;
  publisher: string;
  published: number | null;
  firstSeen: number;
  isRead: boolean;
  saved: boolean;
  kind: string;
  edition: boolean;
};
type Article = Card & { body: string; url: string | null };
type Listing = { stories: Card[]; hasMore: boolean };
type Scope = { view: "all" | "unread" | "saved"; feed: number | null };
type ImportResult = {
  added: number;
  existing: number;
  skipped: number;
  ids: number[];
  newIds: number[];
};
const initialScope: Scope = { view: "all", feed: null };
const emptyLibrary: Library = { feeds: [], all: 0, unread: 0, saved: 0 };
const date = (seconds: number) =>
  new Intl.DateTimeFormat(undefined, {
    month: "short",
    day: "numeric",
    year: "numeric",
  }).format(seconds * 1000);
const time = (seconds: number) =>
  new Intl.DateTimeFormat(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  }).format(seconds * 1000);
const reason = (e: unknown) => (e instanceof Error ? e.message : String(e));
function iconLogo() {
  return (
    <span className="wire-logo" aria-hidden="true">
      W
    </span>
  );
}
function App() {
  const [lib, setLib] = useState<Library>(emptyLibrary),
    [ready, setReady] = useState(false);
  const [scope, setScope] = useState<Scope>(initialScope),
    [search, setSearch] = useState(""),
    [term, setTerm] = useState("");
  const [rows, setRows] = useState<Card[]>([]),
    [more, setMore] = useState(false),
    [listBusy, setListBusy] = useState(false);
  const [selected, setSelected] = useState<number | null>(null),
    [article, setArticle] = useState<Article | null>(null);
  const [revision, setRevision] = useState(0),
    [busy, setBusy] = useState(false),
    [progress, setProgress] = useState(""),
    [notice, setNotice] = useState("");
  const [manage, setManage] = useState(false),
    [isOnline, setOnline] = useState(navigator.onLine),
    [menu, setMenu] = useState(false);
  const [panel, setPanel] = useState<"home" | "reader" | "catalog" | "search">(
    "home",
  );
  const [channelTarget, setChannelTarget] = useState<{
    topic: string;
    url: string;
  } | null>(null);
  const [subscribing, setSubscribing] = useState(false);
  const [downloads, setDownloads] = useState<number[]>([]);
  const subscriptionPending = useRef(false);
  const file = useRef<HTMLInputElement>(null),
    searchBox = useRef<HTMLInputElement>(null),
    sheet = useRef<HTMLDialogElement>(null);
  const desk = useRef<HTMLElement>(null),
    working = useRef(false),
    acting = useRef(false),
    listTicket = useRef(0),
    metaTicket = useRef(0),
    focusTicket = useRef(0);
  const frontier = lib.feeds.find((f) => f.edition),
    source = lib.feeds.find((f) => f.id === scope.feed);
  const personal = lib.feeds.filter((f) => !f.edition),
    enabled = lib.feeds.filter((f) => f.enabled);
  const label =
    source?.name ??
    { all: "All stories", unread: "Unread", saved: "Saved stories" }[
      scope.view
    ];
  const groups = useMemo(() => {
    const folders = new Map<string, Feed[]>();
    for (const f of lib.feeds.filter((f) => !f.edition)) {
      for (const path of f.folders.length ? f.folders : [[]]) {
        const key = JSON.stringify(path);
        const group = folders.get(key) ?? [];
        group.push(f);
        folders.set(key, group);
      }
    }
    return [...folders.entries()].sort(([a], [b]) => a.localeCompare(b));
  }, [lib.feeds]);
  const refreshMeta = useCallback(async () => {
    const current = ++metaTicket.current;
    const next = await invoke<Library>("library");
    if (current === metaTicket.current) {
      setLib(next);
      setReady(true);
    }
  }, []);
  useEffect(() => {
    refreshMeta().catch((err) => setNotice(reason(err)));
  }, [refreshMeta]);
  useEffect(() => {
    const t = setTimeout(() => setTerm(search.trim()), 130);
    return () => clearTimeout(t);
  }, [search]);
  useEffect(() => {
    const changed = () => setOnline(navigator.onLine);
    window.addEventListener("online", changed);
    window.addEventListener("offline", changed);
    return () => {
      window.removeEventListener("online", changed);
      window.removeEventListener("offline", changed);
    };
  }, []);
  useEffect(() => {
    let live = true;
    const t = ++listTicket.current;
    setListBusy(true);
    invoke<Listing>("list_stories", { ...scope, search: term, offset: 0 })
      .then((p) => {
        if (live && t === listTicket.current) {
          setRows(p.stories);
          setMore(p.hasMore);
        }
      })
      .catch((err) => {
        if (live) setNotice(reason(err));
      })
      .finally(() => {
        if (live && t === listTicket.current) setListBusy(false);
      });
    return () => {
      live = false;
    };
  }, [scope, term, revision]);
  useEffect(() => {
    let live = true;
    if (selected === null) {
      setArticle(null);
      return;
    }
    invoke<Article>("get_story", { id: selected })
      .then((a) => {
        if (live) setArticle(a);
      })
      .catch((err) => {
        if (live) {
          setArticle(null);
          setNotice(reason(err));
        }
      });
    return () => {
      live = false;
    };
  }, [selected, revision]);
  useEffect(() => {
    desk.current?.scrollTo(0, 0);
  }, [selected]);
  useEffect(() => {
    if (manage && !sheet.current?.open) sheet.current?.showModal();
    else if (!manage && sheet.current?.open) sheet.current.close();
  }, [manage]);
  function selectScope(next: Scope) {
    ++focusTicket.current;
    setPanel("reader");
    setMenu(false);
    setScope(next);
    setSearch("");
    setTerm("");
    setSelected(null);
    setArticle(null);
    setRows([]);
    setMore(false);
  }
  async function mark(id: number, read: boolean | null, saved: boolean | null) {
    await invoke("set_story_flags", { id, read, saved });
    const update = <T extends Card>(c: T): T =>
      c.id !== id
        ? c
        : { ...c, isRead: read ?? c.isRead, saved: saved ?? c.saved };
    setArticle((cur) => (cur ? update(cur) : cur));
    setRows((cur) =>
      cur
        .map(update)
        .filter(
          (c) =>
            (scope.view !== "saved" || c.saved) &&
            (scope.view !== "unread" || !c.isRead),
        ),
    );
    await refreshMeta();
  }
  async function pick(c: Pick<Card, "id" | "isRead">) {
    const t = ++focusTicket.current;
    try {
      if (!c.isRead) await mark(c.id, true, null);
      if (t === focusTicket.current) setSelected(c.id);
    } catch (e) {
      setNotice(reason(e));
    }
  }
  async function flag(which: "saved" | "read") {
    if (!article || acting.current) return;
    acting.current = true;
    try {
      await mark(
        article.id,
        which === "read" ? !article.isRead : null,
        which === "saved" ? !article.saved : null,
      );
    } catch (e) {
      setNotice(reason(e));
    } finally {
      acting.current = false;
    }
  }
  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      if (
        manage ||
        panel !== "reader" ||
        e.ctrlKey ||
        e.metaKey ||
        e.altKey ||
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLTextAreaElement
      )
        return;
      const k = e.key.toLowerCase();
      if (k === "/") {
        e.preventDefault();
        searchBox.current?.focus();
      }
      if (k === "s" && article) {
        e.preventDefault();
        void flag("saved");
      }
      if ((k === "j" || k === "k") && rows.length) {
        e.preventDefault();
        const at = rows.findIndex((r) => r.id === selected);
        const i =
          at < 0
            ? 0
            : Math.max(0, Math.min(rows.length - 1, at + (k === "j" ? 1 : -1)));
        void pick(rows[i]);
      }
    };
    window.addEventListener("keydown", keys);
    return () => window.removeEventListener("keydown", keys);
  });
  async function loadMore() {
    if (listBusy) return;
    const t = listTicket.current;
    setListBusy(true);
    try {
      const p = await invoke<Listing>("list_stories", {
        ...scope,
        search: term,
        offset: rows.length,
      });
      if (t === listTicket.current) {
        setRows((prev) => [
          ...prev,
          ...p.stories.filter((r) => !prev.some((v) => v.id === r.id)),
        ]);
        setMore(p.hasMore);
      }
    } catch (e) {
      setNotice(reason(e));
    } finally {
      if (t === listTicket.current) setListBusy(false);
    }
  }
  async function updateFeeds(ids: number[], prefix: string) {
    let cursor = 0,
      done = 0,
      failed = 0;
    const unique = [...new Set(ids)];
    async function worker() {
      while (cursor < unique.length) {
        const id = unique[cursor++];
        setProgress(`Refreshing ${done} of ${unique.length}`);
        try {
          await invoke("refresh_feed", { id });
        } catch {
          failed++;
        }
        done++;
        setProgress(`Refreshing ${done} of ${unique.length}`);
        if (done === 1 || done % 8 === 0) {
          setRevision((v) => v + 1);
          await refreshMeta();
        }
      }
    }
    await Promise.all(
      Array.from({ length: Math.min(4, unique.length) }, worker),
    );
    await refreshMeta();
    setRevision((v) => v + 1);
    setNotice(
      prefix +
        (failed
          ? ` ${failed} of ${done} sources failed to refresh. See Sources for details.`
          : ` ${done} ${done === 1 ? "source" : "sources"} refreshed.`),
    );
  }
  async function task(fn: () => Promise<void>) {
    if (working.current) return;
    working.current = true;
    setBusy(true);
    setNotice("");
    setProgress("Updating library");
    try {
      await fn();
    } catch (err) {
      setNotice(reason(err));
    } finally {
      working.current = false;
      setBusy(false);
      setProgress("");
    }
  }
  async function subscribe(topic: string, url: string | null) {
    if (subscriptionPending.current) return;
    subscriptionPending.current = true;
    setSubscribing(true);
    try {
      const result = await invoke<ImportResult>("subscribe_catalog", {
        topic,
        url,
      });
      await refreshMeta();
      const message = result.added
        ? `Added ${result.added} ${result.added === 1 ? "channel" : "channels"} to ${topic}.`
        : `Filed your existing subscriptions under ${topic}.`;
      setNotice(
        message +
          (!navigator.onLine
            ? " Refresh when online to download stories."
            : ""),
      );
      if (navigator.onLine && result.newIds.length) {
        setDownloads((current) => [...current, ...result.newIds]);
      }
    } catch (e) {
      setNotice(reason(e));
    } finally {
      subscriptionPending.current = false;
      setSubscribing(false);
    }
  }
  useEffect(() => {
    if (busy || working.current || !downloads.length) return;
    setDownloads([]);
    void task(() => updateFeeds(downloads, "Subscription update."));
  }, [busy, downloads]);
  function browseLibrary() {
    setMenu(false);
    setChannelTarget(null);
    setPanel("catalog");
  }
  function openMatch(hit: SearchHit) {
    if (hit.kind === "channel" && hit.topic) {
      setChannelTarget({ topic: hit.topic, url: hit.key });
      setPanel("catalog");
    } else {
      selectScope({
        view: hit.savedOnly ? "saved" : "all",
        feed: hit.savedOnly ? null : hit.feedId,
      });
      if (hit.kind === "story")
        void pick({ id: Number(hit.key), isRead: false });
    }
  }
  async function importFile(f: File) {
    await task(async () => {
      if (f.size > 8_000_000)
        throw Error("Choose an OPML file smaller than 8 MB.");
      const bytes = new Uint8Array(await f.arrayBuffer());
      const enc =
        bytes[0] === 255 && bytes[1] === 254
          ? "utf-16le"
          : bytes[0] === 254 && bytes[1] === 255
            ? "utf-16be"
            : "utf-8";
      const xml = new TextDecoder(enc).decode(bytes);
      const report = await invoke<ImportResult>("import_opml", { xml });
      selectScope(initialScope);
      await refreshMeta();
      const summary = `Imported ${report.added} new, ${report.existing} already in your library${report.skipped ? ", " + report.skipped + " invalid" : ""}.`;
      if (navigator.onLine) {
        await updateFeeds(report.ids, summary);
      } else {
        setNotice(summary + " Refresh when online to download stories.");
      }
    });
  }
  async function edition(on: boolean) {
    await task(async () => {
      const id = await invoke<number>("set_frontier", { enabled: on });
      await refreshMeta();
      if (on) {
        selectScope({ view: "all", feed: id });
        await updateFeeds([id], "The Frontier added.");
      } else {
        selectScope(initialScope);
        setRevision((v) => v + 1);
        setNotice("The Frontier removed. Saved stories remain in Saved.");
      }
    });
  }
  const refresh = () =>
    task(() =>
      updateFeeds(
        panel === "reader" && source ? [source.id] : enabled.map((f) => f.id),
        "",
      ),
    );
  const welcome = ready && !enabled.length && !lib.saved;
  const statusErrors = enabled.filter((f) => f.error).length;
  return (
    <div className="app">
      <header className="top">
        <div className="brand">
          {iconLogo()}
          <span>
            SmartAI <b>Wire</b>
          </span>
        </div>
        <div className="actions">
          <button
            className="button light"
            onClick={() => file.current?.click()}
            disabled={busy}
          >
            <ArrowDownToLine size={15} /> Import OPML
          </button>
          <button
            className="button"
            onClick={() => void refresh()}
            disabled={busy || !enabled.length}
          >
            {busy ? (
              <LoaderCircle className="spin" size={15} />
            ) : (
              <RefreshCw size={15} />
            )}
            Refresh
          </button>
        </div>
      </header>
      <input
        ref={file}
        aria-label="Import an OPML file"
        className="file"
        type="file"
        accept=".opml,.xml,text/xml,application/xml,text/x-opml"
        onChange={(e) => {
          const f = e.target.files?.[0];
          e.target.value = "";
          if (f) void importFile(f);
        }}
      />
      <div className="mobilebar">
        <button onClick={() => setMenu(!menu)}>
          <ListFilter size={15} /> Library
        </button>
        <span>
          {panel === "catalog"
            ? "Feed library"
            : panel === "search"
              ? "Semantic search"
              : panel === "home"
                ? "Front page"
                : label}
        </span>
      </div>
      <div className="workspace">
        <aside className={"sidebar" + (menu ? " show" : "")}>
          <div className="sideScroll">
            <h2 className="eyebrow">Library</h2>
            <button
              className={"sideRow" + (panel === "home" ? " current" : "")}
              onClick={() => {
                setPanel("home");
                setMenu(false);
              }}
            >
              <Newspaper size={17} />
              <span>Front page</span>
            </button>
            {(
              [
                {
                  view: "all",
                  name: "All stories",
                  icon: Inbox,
                  count: lib.all,
                },
                {
                  view: "unread",
                  name: "Unread",
                  icon: CircleDot,
                  count: lib.unread,
                },
                {
                  view: "saved",
                  name: "Saved",
                  icon: Bookmark,
                  count: lib.saved,
                },
              ] as const
            ).map((s) => (
              <button
                key={s.view}
                className={
                  "sideRow " +
                  (panel === "reader" &&
                  scope.feed === null &&
                  scope.view === s.view
                    ? "current"
                    : "")
                }
                onClick={() => selectScope({ view: s.view, feed: null })}
              >
                <s.icon size={17} />
                <span>{s.name}</span>
                <small>{s.count.toLocaleString()}</small>
              </button>
            ))}
            <button
              className={"sideRow" + (panel === "catalog" ? " current" : "")}
              onClick={browseLibrary}
              aria-current={panel === "catalog" ? "page" : undefined}
            >
              <LibraryBig size={17} />
              <span>Feed library</span>
            </button>
            <button
              className={"sideRow" + (panel === "search" ? " current" : "")}
              aria-current={panel === "search" ? "page" : undefined}
              onClick={() => {
                setPanel("search");
                setMenu(false);
              }}
            >
              <Search size={17} />
              <span>Semantic search</span>
            </button>
            {lib.feeds.some((f) => f.enabled && f.pinned) && (
              <section aria-label="Pinned feeds">
                <div className="sideHeading">
                  <h2 className="eyebrow">Pinned feeds</h2>
                </div>
                {lib.feeds
                  .filter((f) => f.enabled && f.pinned)
                  .map((f) => (
                    <button
                      key={f.id}
                      className={
                        "sideRow" +
                        (panel === "reader" && scope.feed === f.id
                          ? " current"
                          : "")
                      }
                      onClick={() => selectScope({ view: "all", feed: f.id })}
                    >
                      <Pin size={14} />
                      <span>{f.name}</span>
                      <small>{f.unread}</small>
                    </button>
                  ))}
              </section>
            )}
            <div className="sideHeading">
              <h2 className="eyebrow">Editions</h2>
            </div>
            {frontier?.enabled ? (
              <button
                className={
                  "sideRow " +
                  (panel === "reader" && scope.feed === frontier.id
                    ? "current"
                    : "")
                }
                onClick={() => selectScope({ view: "all", feed: frontier.id })}
              >
                <Newspaper size={17} />
                <span>The Frontier</span>
                <small>{frontier.unread}</small>
              </button>
            ) : (
              <button
                className="sideRow addEdition"
                disabled={busy}
                onClick={() => void edition(true)}
              >
                <Plus size={16} />
                <span>Add The Frontier</span>
              </button>
            )}
            <div className="sideHeading">
              <h2 className="eyebrow">Subscriptions</h2>
              <button
                className="bare"
                title="Import OPML"
                aria-label="Import subscriptions"
                onClick={() => file.current?.click()}
                disabled={busy}
              >
                <Plus size={15} />
              </button>
            </div>
            {!groups.length && (
              <p className="sideHint">
                Add channels from the feed library or import your OPML.
              </p>
            )}
            {groups.map(([key, feeds]) => {
              const path: string[] = JSON.parse(key);
              return (
                <details className="folderGroup" key={key} open>
                  <summary>
                    <ChevronDown size={12} />
                    <Folder size={14} />
                    <span>{path.join(" / ") || "Feeds"}</span>
                  </summary>
                  {feeds.map((f) => (
                    <button
                      className={
                        "sourceRow " +
                        (panel === "reader" && scope.feed === f.id
                          ? "current"
                          : "")
                      }
                      key={f.id}
                      onClick={() => selectScope({ view: "all", feed: f.id })}
                      title={f.name}
                    >
                      {f.error ? (
                        <Circle className="errorDot" size={8} />
                      ) : (
                        <Rss size={12} />
                      )}
                      <span>{f.name}</span>
                    </button>
                  ))}
                </details>
              );
            })}
          </div>
          <button className="manage" onClick={() => setManage(true)}>
            <Settings2 size={16} />
            Sources{statusErrors > 0 && <small>{statusErrors} alerts</small>}
          </button>
        </aside>
        <SemanticSearch
          active={panel === "search"}
          revision={revision}
          onOpen={openMatch}
        />
        {panel === "home" ? (
          <FrontPage
            revision={revision}
            onBrowse={browseLibrary}
            onImport={() => file.current?.click()}
            onRead={(s) => {
              selectScope({ view: "all", feed: s.feed });
              void pick({ id: s.id, isRead: false });
            }}
          />
        ) : panel === "search" ? null : panel === "catalog" ? (
          <FeedLibrary
            target={channelTarget}
            feeds={lib.feeds}
            saving={subscribing || !ready}
            onSubscribe={(topic, url) => void subscribe(topic, url)}
            onRead={(feed) => selectScope({ view: "all", feed })}
            onBack={() => setPanel(channelTarget ? "search" : "reader")}
          />
        ) : welcome ? (
          <main className="welcome">
            <div className="eyebrow">
              <span className="statusDot" /> Local reading desk
            </div>
            <h1>
              Bring your feeds
              <br />
              to <i>Wire.</i>
            </h1>
            <p>
              Choose channels from the feed library or bring your subscriptions
              from another reader.
            </p>
            <button className="button primary" onClick={browseLibrary}>
              <LibraryBig size={16} /> Browse topic packs{" "}
              <ChevronRight size={15} />
            </button>
            <div className="welcomeCards">
              <div className="welcomeCard">
                <span className="tileIcon">
                  <Rss size={23} />
                </span>
                <h3>Your subscriptions</h3>
                <p>
                  Open an OPML file from your current reader. Wire keeps its
                  folders.
                </p>
                <button
                  className="button primary"
                  disabled={busy}
                  onClick={() => file.current?.click()}
                >
                  Choose OPML file <ChevronRight size={15} />
                </button>
              </div>
              <div className="welcomeCard frontierCard">
                <span className="tileIcon">
                  <Layers size={23} />
                </span>
                <h3>The Frontier</h3>
                <p>
                  Try the SmartAI Systems edition covering research, releases
                  and news.
                </p>
                <button
                  className="button editionButton"
                  disabled={busy}
                  onClick={() => void edition(true)}
                >
                  Add edition <Plus size={15} />
                </button>
              </div>
            </div>
          </main>
        ) : (
          <>
            <section className="inboxPane">
              <div className="paneHead">
                <div className="eyebrow">
                  {source?.edition
                    ? "SmartAI Systems edition"
                    : source
                      ? "Subscription"
                      : "Personal library"}
                </div>
                <h1>{label}</h1>
                {source && !source.edition && (
                  <button
                    className="button plain"
                    aria-pressed={source.pinned}
                    onClick={() =>
                      void invoke("set_feed_pin", {
                        id: source.id,
                        pinned: !source.pinned,
                      })
                        .then(refreshMeta)
                        .catch((e) => setNotice(reason(e)))
                    }
                  >
                    <Pin size={14} />
                    {source.pinned ? "Unpin feed" : "Pin feed"}
                  </button>
                )}
                <div className="search">
                  <Search size={15} />
                  <input
                    ref={searchBox}
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                    placeholder="Search stories"
                    aria-label="Search stories"
                  />
                  {search ? (
                    <button
                      className="bare"
                      aria-label="Clear search"
                      onClick={() => setSearch("")}
                    >
                      <X size={13} />
                    </button>
                  ) : (
                    <kbd>/</kbd>
                  )}
                </div>
              </div>
              <div className="storyList">
                {rows.map((r) => (
                  <button
                    key={r.id}
                    className={
                      "storyCard " +
                      (r.id === selected ? "selected " : "") +
                      (r.isRead ? "read" : "")
                    }
                    onClick={() => void pick(r)}
                    aria-pressed={r.id === selected}
                  >
                    <div className="cardMeta">
                      <span className={"storyDot " + (r.isRead ? "off" : "")} />
                      <span>{r.publisher}</span>
                      {r.saved && <Bookmark size={12} fill="currentColor" />}
                    </div>
                    <strong>{r.title}</strong>
                    <div className="cardDate">
                      {date(r.published ?? r.firstSeen)}
                      {r.edition ? " · " + r.kind : ""}
                    </div>
                  </button>
                ))}
                {!rows.length && !listBusy && (
                  <div className="emptyList">
                    {term
                      ? "No matching stories."
                      : busy
                        ? "Downloading feed entries…"
                        : scope.view === "saved"
                          ? "Your saved stories will appear here."
                          : scope.view === "unread"
                            ? "You’re all caught up."
                            : source?.error
                              ? "Could not refresh this source. Open Sources for details."
                              : "No stories downloaded yet."}
                  </div>
                )}
                {more && (
                  <button
                    className="loadMore"
                    disabled={listBusy}
                    onClick={() => void loadMore()}
                  >
                    Load more stories
                  </button>
                )}
              </div>
            </section>
            <main className="reader" ref={desk}>
              {article && selected === article.id ? (
                <article className="article">
                  <div className="readingMeta">
                    <span className="eyebrow">
                      {article.edition
                        ? "The Frontier / " + article.kind
                        : "From your feeds"}
                    </span>
                    <button
                      className={"save " + (article.saved ? "on" : "")}
                      aria-pressed={article.saved}
                      title="Save or unsave (S)"
                      onClick={() => void flag("saved")}
                    >
                      <Bookmark
                        size={15}
                        fill={article.saved ? "currentColor" : "none"}
                      />
                      {article.saved ? "Saved" : "Save story"}
                    </button>
                  </div>
                  <h2>{article.title}</h2>
                  <div className="byline">
                    <b>{article.publisher}</b>
                    <span>·</span>
                    {article.published
                      ? date(article.published)
                      : "Received " + date(article.firstSeen)}
                  </div>
                  <div className="prose">
                    {article.body ? (
                      article.body
                        .split(/\n\s*\n/)
                        .map((p, i) => <p key={i}>{p}</p>)
                    ) : (
                      <p className="muted">
                        The publisher provided a headline only. Open the
                        original to read the article online.
                      </p>
                    )}
                  </div>
                  <div className="articleTools">
                    {article.url && (
                      <button
                        className="button primary"
                        onClick={() =>
                          void invoke("open_original", {
                            id: article.id,
                          }).catch((e) => setNotice(reason(e)))
                        }
                      >
                        Open original <ArrowUpRight size={15} />
                      </button>
                    )}
                    <button
                      className="button plain"
                      onClick={() => void flag("read")}
                    >
                      {article.isRead ? (
                        <Circle size={14} />
                      ) : (
                        <CircleCheck size={14} />
                      )}
                      Mark {article.isRead ? "unread" : "read"}
                    </button>
                  </div>
                  <div className="offlineNote">
                    <Database size={13} />
                    {article.edition
                      ? "Edition summary stored on this device"
                      : "Feed text stored on this device"}
                  </div>
                </article>
              ) : (
                <div className="pickStory">
                  <BookOpen size={38} strokeWidth={1.25} />
                  <h2>{ready ? "Choose a story" : "Opening your library…"}</h2>
                  <p>
                    {ready
                      ? "Select a headline to read its downloaded text."
                      : "Loading stories from this device."}
                  </p>
                  {rows.length > 0 && (
                    <button
                      className="button plain"
                      onClick={() => void pick(rows[0])}
                    >
                      Read first story <ChevronRight size={14} />
                    </button>
                  )}
                </div>
              )}
            </main>
          </>
        )}
      </div>
      <footer className="status">
        <div>
          {busy ? (
            <LoaderCircle size={13} className="spin" />
          ) : !isOnline ? (
            <WifiOff size={13} />
          ) : (
            <span className="statusDot" />
          )}
          <span role="status">
            {busy
              ? progress
              : notice ||
                (!isOnline
                  ? "Offline · reading from this device"
                  : "Your library is stored on this device")}
          </span>
        </div>
        <span className="statusCounts">
          {personal.length} {personal.length === 1 ? "feed" : "feeds"} ·{" "}
          {lib.saved} saved
        </span>
      </footer>
      <dialog
        ref={sheet}
        className="sourcesDialog"
        onCancel={() => setManage(false)}
        onClose={() => setManage(false)}
      >
        <div className="dialogHead">
          <div>
            <div className="eyebrow">Library settings</div>
            <h2>Sources</h2>
          </div>
          <button
            className="square"
            onClick={() => setManage(false)}
            aria-label="Close sources"
          >
            <X size={18} />
          </button>
        </div>
        <div className="sourceSettings">
          <div className="editionSettings">
            <div>
              <b>The Frontier</b>
              <p>
                {frontier?.enabled
                  ? frontier.editionAt
                    ? "Downloaded edition · " + time(frontier.editionAt)
                    : "Waiting for the first edition"
                  : "Optional SmartAI Systems edition"}
              </p>
            </div>
            <button
              className="button"
              disabled={busy}
              onClick={() => void edition(!frontier?.enabled)}
            >
              {frontier?.enabled ? "Remove edition" : "Add edition"}
            </button>
          </div>
          {enabled.map((f) => (
            <div className="healthRow" key={f.id}>
              <div>
                <b>{f.name}</b>
                <p className={f.error ? "errorText" : ""}>
                  {f.error ??
                    (f.checked
                      ? "Last refreshed " + time(f.checked)
                      : "Awaiting first refresh")}
                </p>
              </div>
              <button
                className="square"
                title={"Refresh " + f.name}
                aria-label={"Refresh " + f.name}
                disabled={busy}
                onClick={() => void task(() => updateFeeds([f.id], ""))}
              >
                <RefreshCw size={14} />
              </button>
            </div>
          ))}
        </div>
      </dialog>
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
