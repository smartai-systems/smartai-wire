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
  Info,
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
import { FeedMenu, type MenuAnchor } from "./FeedMenu";
import { ImportFeeds, type ImportResult } from "./ImportFeeds";
import { AddFeed } from "./AddFeed";
import { ExportFeeds, type ExportGroup } from "./ExportFeeds";
import manifest from "../package.json";
import "./launch.css";
import { FeedLibrary } from "./FeedLibrary";
import { SemanticSearch, type SearchHit } from "./SemanticSearch";
import "./semantic.css";
import { FrontPage } from "./FrontPage";
import "./front-page.css";
import "./imprint.css";
import { ArticleDetails, type Metadata } from "./ArticleDetails";
import {
  AutoLoadMediaSwitch,
  MediaPreferenceProvider,
} from "./MediaPreference";
import { PublisherLink, publisherUrl } from "./PublisherLink";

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
  mediaKind: string | null;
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
type Article = Card & { metadata: Metadata; body: string; url: string | null };
type Listing = { stories: Card[]; hasMore: boolean };
type Scope = { view: "all" | "unread" | "saved"; feed: number | null };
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
function App() {
  const [lib, setLib] = useState<Library>(emptyLibrary),
    [ready, setReady] = useState(false);
  const [scope, setScope] = useState<Scope>(initialScope),
    [search, setSearch] = useState(""),
    [tag, setTag] = useState<string | null>(null),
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
  const [panel, setPanel] = useState<"home" | "reader" | "catalog" | "search" | "start">(
    "home",
  );
  const [catalogReturn, setCatalogReturn] = useState<
    "home" | "reader" | "search"
  >("reader");
  const [channelTarget, setChannelTarget] = useState<{
    topic: string;
    url: string;
  } | null>(null);
  const [subscribing, setSubscribing] = useState(false);
  const [downloads, setDownloads] = useState<number[]>([]);
  const [adding, setAdding] = useState(false),
    [exporting, setExporting] = useState<{
      groups: ExportGroup[];
      initialGroup?: string;
    } | null>(null),
    [removing, setRemoving] = useState<number | null>(null);
  const subscriptionPending = useRef(false);
  const [importing, setImporting] = useState(false),
    [feedMenu, setFeedMenu] = useState<MenuAnchor | null>(null);
  const menuFeed = lib.feeds.find((f) => f.id === feedMenu?.id);
  const pendingFirst = useRef<number | null>(null);
  const searchBox = useRef<HTMLInputElement>(null),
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
    invoke<Listing>("list_stories", { ...scope, search: term, tag, offset: 0 })
      .then((p) => {
        if (live && t === listTicket.current) {
          setRows(p.stories);
          setMore(p.hasMore);
          if (
            scope.feed !== null &&
            pendingFirst.current === scope.feed &&
            p.stories.length
          )
            void pick(p.stories[0]);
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
  }, [scope, term, tag, revision]);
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
    ++listTicket.current;
    pendingFirst.current = next.feed;
    setPanel("reader");
    setMenu(false);
    setScope(next);
    setTag(null);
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
    pendingFirst.current = null;
    const t = ++focusTicket.current;
    try {
      if (!c.isRead) await mark(c.id, true, null);
      if (t === focusTicket.current) setSelected(c.id);
    } catch (e) {
      setNotice(reason(e));
    }
  }
  // Only an explicit headline action opens the browser. Feed changes and J/K stay local.
  async function visit(id: number, knownUrl?: string | null, isRead = false) {
    try {
      const url = knownUrl === undefined ? (await invoke<Article>("get_story", { id })).url : knownUrl;
      if (!url || !publisherUrl(url)) {
        setNotice("No publisher link is available. Use Story information to view the local copy.");
        return;
      }
      await invoke("open_publisher", { url });
      if (!isRead) await mark(id, true, null);
    } catch (e) {
      setNotice(reason(e));
    }
  }
  function showDetails(id: number) {
    pendingFirst.current = null;
    ++focusTicket.current;
    setSelected(id);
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
        feedMenu ||
        document.querySelector("dialog[open]") ||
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
        tag,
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
  // Use the latest library without restarting the clock on every refresh or render.
  const autoUpdate = useRef(() => {});
  autoUpdate.current = () => {
    if (
      !navigator.onLine ||
      working.current ||
      subscriptionPending.current ||
      downloads.length
    )
      return;
    const stale = enabled
      .filter((f) => !f.checked || Date.now() / 1000 - f.checked >= 1800)
      .map((f) => f.id);
    if (stale.length) void task(() => updateFeeds(stale, "Automatic refresh."));
  };
  useEffect(() => {
    if (!ready) return;
    autoUpdate.current();
    const interval = window.setInterval(
      () => autoUpdate.current(),
      15 * 60 * 1000,
    );
    const online = () => autoUpdate.current();
    window.addEventListener("online", online);
    return () => {
      window.clearInterval(interval);
      window.removeEventListener("online", online);
    };
  }, [ready]);
  function previewMedia() {
    setCatalogReturn(panel === "home" ? "home" : "reader");
    setMenu(false);
    setChannelTarget({
      topic: "Technology",
      url: "https://feeds.bbci.co.uk/news/technology/rss.xml",
    });
    setPanel("catalog");
  }
  async function removeFeed(id: number) {
    await task(async () => {
      await invoke("unsubscribe_feed", { id });
      setRemoving(null);
      if (scope.feed === id) selectScope(initialScope);
      await refreshMeta();
      setRevision((v) => v + 1);
      setNotice("Unsubscribed. Saved stories are still in Saved.");
    });
  }
  function browseLibrary() {
    setCatalogReturn(panel === "home" ? "home" : "reader");
    setMenu(false);
    setChannelTarget(null);
    setPanel("catalog");
  }
  function openMatch(hit: SearchHit, details = false) {
    if (hit.kind === "story" && !details) {
      void visit(Number(hit.key));
      return;
    }
    if (hit.kind === "channel" && hit.topic) {
      setCatalogReturn("search");
      setChannelTarget({ topic: hit.topic, url: hit.key });
      setPanel("catalog");
    } else {
      selectScope({
        view: hit.savedOnly ? "saved" : "all",
        feed: hit.savedOnly ? null : hit.feedId,
      });
      if (hit.kind === "story")
        showDetails(Number(hit.key));
    }
  }
  function imported(report: ImportResult) {
    setImporting(false);
    selectScope(
      report.ids.length === 1
        ? { view: "all", feed: report.ids[0] }
        : initialScope,
    );
    void refreshMeta().catch((e) => setNotice(reason(e)));
    setRevision((v) => v + 1);
    setNotice(
      "Imported " +
        report.added +
        " new channels · " +
        report.existing +
        " existing.",
    );
    if (navigator.onLine && report.newIds.length)
      setDownloads((current) => [...current, ...report.newIds]);
  }
  function pinFeed(f: Feed) {
    void invoke("set_feed_pin", { id: f.id, pinned: !f.pinned })
      .then(refreshMeta)
      .catch((e) => setNotice(reason(e)));
  }
  function menuProps(f: Feed) {
    const show = (trigger: HTMLButtonElement, x: number, y: number) =>
      setFeedMenu({ id: f.id, trigger, x, y });
    return {
      "aria-haspopup": "menu" as const,
      onContextMenu: (e: React.MouseEvent<HTMLButtonElement>) => {
        e.preventDefault();
        const r = e.currentTarget.getBoundingClientRect();
        show(e.currentTarget, e.clientX || r.left, e.clientY || r.bottom);
      },
      onKeyDown: (e: React.KeyboardEvent<HTMLButtonElement>) => {
        if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
          e.preventDefault();
          const r = e.currentTarget.getBoundingClientRect();
          show(e.currentTarget, r.left, r.bottom);
        }
      },
    };
  }
  useEffect(() => {
    if (manage && removing !== null)
      sheet.current
        ?.querySelector<HTMLButtonElement>(
          ".removeConfirm button:not(:disabled)",
        )
        ?.focus();
    if (!manage) setRemoving(null);
  }, [manage, removing]);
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
  const [introComplete, setIntroComplete] = useState(() => {
    try { return localStorage.getItem("wire.started") === "yes"; }
    catch { return false; }
  });
  const finishIntro = useCallback(() => {
    setIntroComplete(true);
    try { localStorage.setItem("wire.started", "yes"); } catch { /* Session choice still applies. */ }
  }, []);
  useEffect(() => {
    if (ready && !welcome && !introComplete) finishIntro();
  }, [ready, welcome, introComplete, finishIntro]);
  const showIntro = panel === "start" || (panel === "home" && welcome && !introComplete);
  function openFooterLink(event: React.MouseEvent<HTMLAnchorElement>) {
    event.preventDefault();
    const url = event.currentTarget.href;
    const launch = url.startsWith("mailto:") ? invoke("open_feedback") : invoke("open_publisher", {url});
    void launch.catch((e) => setNotice(reason(e)));
  }
  const statusErrors = enabled.filter((f) => f.error).length;
  return (
    <div
      className="app"
      onDragOver={(e) => {
        if (e.dataTransfer.types.includes("Files")) e.preventDefault();
      }}
      onDrop={(e) => {
        if (e.dataTransfer.types.includes("Files")) e.preventDefault();
      }}
    >
      <header className="top">
        <div className="brand">
          <img className="wireLogo" src="/smartai-mark.svg" width="35" height="35" alt="" />
          <img className="wireName" src="/smartai-wire.svg" alt="SmartAI Wire" />
        </div>
        <div className="actions">
          <AutoLoadMediaSwitch />
          <button className="button" onClick={() => setAdding(true)}>
            <Rss size={15} /> Add feed
          </button>
          <button className="button light" onClick={() => setImporting(true)}>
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
                      {...menuProps(f)}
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
                {...menuProps(frontier)}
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
                title="Add feed by URL"
                aria-label="Add feed by URL"
                onClick={() => setAdding(true)}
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
                      {...menuProps(f)}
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
        {panel === "home" && !showIntro ? (
          <FrontPage
            onPreview={previewMedia}
            onAdd={() => setAdding(true)}
            revision={revision}
            onBrowse={browseLibrary}
            onImport={() => setImporting(true)}
            onRead={(s, details) => {
              if (!details) { void visit(s.id, s.url); return; }
              selectScope({ view: "all", feed: s.feed });
              showDetails(s.id);
            }}
          />
        ) : panel === "search" ? null : panel === "catalog" ? (
          <FeedLibrary
            key={channelTarget?.url ?? "browse"}
            onExport={(groups, initialGroup) =>
              setExporting({ groups, initialGroup })
            }
            onTag={(topic) => {
              selectScope(initialScope);
              setTag(topic);
            }}
            target={channelTarget}
            feeds={lib.feeds}
            saving={subscribing || !ready}
            onSubscribe={(topic, url) => void subscribe(topic, url)}
            onRead={(feed) => selectScope({ view: "all", feed })}
            backLabel={
              catalogReturn === "home"
                ? "Back to front page"
                : catalogReturn === "search"
                  ? "Back to results"
                  : "Back to reader"
            }
            onBack={() => setPanel(catalogReturn)}
          />
        ) : showIntro || welcome ? (
          <main className="welcome">
            <div className="eyebrow">
              Getting started
            </div>
            <h1>
              Welcome to <i>Wire.</i>
            </h1>
            <p>
              Choose a topic pack, paste a feed address, or bring your subscriptions from another reader.
            </p>
            <button className="button primary" onClick={browseLibrary}>
              <LibraryBig size={16} /> Browse topic packs{" "}
              <ChevronRight size={15} />
            </button>
            <button className="button" onClick={() => setAdding(true)}>
              Add feed by URL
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
                  onClick={() => setImporting(true)}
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
                  onClick={() => frontier?.enabled ? selectScope({view: "all", feed: frontier.id}) : void edition(true)}
                >
                  {frontier?.enabled ? "Open edition" : "Add optional edition"} <ChevronRight size={15} />
                </button>
              </div>
            </div>
            <button className="button introSkip" onClick={() => { finishIntro(); setPanel("home"); }}>
              Go to front page
            </button>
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
                    onClick={() => pinFeed(source)}
                  >
                    <Pin size={14} />
                    {source.pinned ? "Unpin feed" : "Pin feed"}
                  </button>
                )}
                {tag && (
                  <button
                    type="button"
                    className="topicChip activeTopic"
                    aria-label={"Clear topic filter " + tag}
                    onClick={() => setTag(null)}
                  >
                    {tag} ×
                  </button>
                )}
                <div className="search">
                  <Search size={15} />
                  <input
                    ref={searchBox}
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                    onKeyDown={(e) => {
                      if (
                        e.key === "Enter" &&
                        search.trim().startsWith("#") &&
                        search.trim().length > 1
                      ) {
                        setTag(search.trim().slice(1).trim());
                        setSearch("");
                        setTerm("");
                      }
                    }}
                    title="Type #topic and press Enter to filter by an exact topic"
                    placeholder="Search stories or #topic ↵"
                    maxLength={2048}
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
                  <div key={r.id} className="storyLine">
                  <button
                    className={
                      "storyCard " +
                      (r.id === selected ? "selected " : "") +
                      (r.isRead ? "read" : "")
                    }
                    onClick={() => void visit(r.id, undefined, r.isRead)}
                    title="Open original in browser"
                  >
                    <div className="cardMeta">
                      <span className={"storyDot " + (r.isRead ? "off" : "")} />
                      <span>{r.publisher}</span>
                      {r.mediaKind && (
                        <span className="mediaLabel">
                          {r.mediaKind === "file" ? "Attachment" : r.mediaKind}
                        </span>
                      )}
                      {r.saved && <Bookmark size={12} fill="currentColor" />}
                    </div>
                    <strong>{r.title}</strong>
                    <div className="cardDate">
                      {date(r.published ?? r.firstSeen)}
                      {r.edition ? " · " + r.kind : ""}
                    </div>
                  </button>
                  <button className="storyInfo" aria-pressed={r.id === selected}
                    title="Story information and saved text" aria-label={`Story information for ${r.title}`}
                    onClick={() => showDetails(r.id)}><Info size={17} /></button>
                  </div>
                ))}
                {!rows.length && !listBusy && (
                  <div className="emptyList">
                    {term || tag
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
                  <div className="readerLaunch">
                    {article.url ? (
                      <PublisherLink
                        key={article.id}
                        url={article.url}
                        title={article.title}
                      />
                    ) : (
                      <small>This feed entry has no publisher link.</small>
                    )}
                  </div>
                  {article.metadata.media.length > 0 && (
                    <h3 className="mediaHeading">Publisher media</h3>
                  )}
                  <ArticleDetails
                    key={article.id}
                    metadata={article.metadata}
                    activeTag={tag}
                    onTag={setTag}
                  />
                  {article.edition && !article.metadata.media.length && (
                    <small className="editionFormat">
                      The Frontier provides a text summary.{" "}
                      <button className="textAction" onClick={previewMedia}>
                        Preview a feed with media
                      </button>
                    </small>
                  )}
                  <div className="prose">
                    {article.body ? (
                      article.body
                        .split(/\n\s*\n/)
                        .map((p, i) => <p key={i}>{p}</p>)
                    ) : (
                      <p className="muted">
                        The publisher provided a headline only.
                      </p>
                    )}
                  </div>
                  <div className="articleTools">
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
                      ? "Open a headline at the publisher, or choose the info icon for the local copy."
                      : "Loading stories from this device."}
                  </p>
                  {rows.length > 0 && (
                    <button
                      className="button plain"
                      onClick={() => void visit(rows[0].id, undefined, rows[0].isRead)}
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
        <nav className="footerLinks" aria-label="SmartAI Systems">
          <a href="https://smartai.systems/" onClick={openFooterLink}>
            <img src="/smartai-logo.png" width="22" height="22" alt="" />
            smartai.systems
          </a>
          <a href="mailto:feedback@smartai.systems" onClick={openFooterLink} title="Email feedback@smartai.systems">Feedback</a>
        </nav>
        <span className="statusVersion" title={"SmartAI Wire " + manifest.version}>
          v{manifest.version.split("+")[0]} · Build {manifest.version.split("+")[1] ?? "0"}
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
          <div className="sourceActions">
            <button className="button primary" onClick={() => setAdding(true)}>
              Add feed by URL
            </button>
            <button
              className="button"
              disabled={!personal.length}
              onClick={() =>
                setExporting({
                  groups: groups.map(([path, feeds]) => ({
                    path: JSON.parse(path),
                    feeds,
                  })),
                })
              }
            >
              Export feeds…
            </button>
            <button className="button" onClick={() => { setManage(false); setPanel("start"); }}>
              Getting started
            </button>
          </div>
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
              {!f.edition &&
                (removing === f.id ? (
                  <div className="removeConfirm">
                    <small>
                      Saved stories stay in Saved. Other cached stories from
                      this feed will be removed.
                    </small>
                    <button
                      className="button"
                      disabled={busy}
                      onClick={() => void removeFeed(f.id)}
                    >
                      Confirm unsubscribe
                    </button>
                    <button
                      className="button"
                      onClick={() => setRemoving(null)}
                    >
                      Cancel
                    </button>
                  </div>
                ) : (
                  <button
                    className="button"
                    disabled={busy}
                    onClick={() => setRemoving(f.id)}
                  >
                    Unsubscribe
                  </button>
                ))}
            </div>
          ))}
        </div>
        <p className="aboutWire">
          About SmartAI Wire · Version {manifest.version}
        </p>
      </dialog>
      {importing && (
        <ImportFeeds
          known={new Set(personal.map((f) => f.url))}
          onClose={() => setImporting(false)}
          onImported={imported}
        />
      )}
      {feedMenu && menuFeed && (
        <FeedMenu
          anchor={feedMenu}
          name={menuFeed.name}
          onClose={() => setFeedMenu(null)}
          actions={[
            {
              label: "Open channel",
              run: () => selectScope({ view: "all", feed: menuFeed.id }),
            },
            {
              label: "Refresh feed",
              disabled: busy,
              run: () =>
                void task(() => updateFeeds([menuFeed.id], menuFeed.name)),
            },
            ...(menuFeed.edition
              ? [{ label: "Manage edition", run: () => setManage(true) }]
              : [
                  {
                    label: menuFeed.pinned ? "Unpin feed" : "Pin feed",
                    run: () => pinFeed(menuFeed),
                  },
                  {
                    label: "Export feed as OPML…",
                    run: () =>
                      setExporting({
                        groups: (menuFeed.folders.length
                          ? menuFeed.folders
                          : [[]]
                        ).map((path) => ({ path, feeds: [menuFeed] })),
                      }),
                  },
                  {
                    label: "Unsubscribe…",
                    disabled: busy,
                    run: () => {
                      setRemoving(menuFeed.id);
                      setManage(true);
                    },
                  },
                ]),
          ]}
        />
      )}
      {adding && (
        <AddFeed
          onClose={() => setAdding(false)}
          onAdded={(id, needsRefresh) => {
            setAdding(false);
            setManage(false);
            selectScope({ view: "all", feed: id });
            void refreshMeta().catch((e) => setNotice(reason(e)));
            setRevision((v) => v + 1);
            setNotice("Feed is in your library.");
            if (needsRefresh && navigator.onLine) setDownloads((current) => [...current, id]);
          }}
        />
      )}
      {exporting && (
        <ExportFeeds
          {...exporting}
          onClose={() => setExporting(null)}
          onSaved={() => setNotice("OPML export saved.")}
        />
      )}
    </div>
  );
}
createRoot(document.getElementById("root")!).render(
  <MediaPreferenceProvider>
    <App />
  </MediaPreferenceProvider>,
);
