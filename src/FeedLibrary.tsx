import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowLeft,
  ArrowRight,
  BookOpen,
  Check,
  ChevronDown,
  ChevronRight,
  LibraryBig,
  ListPlus,
  LoaderCircle,
  Plus,
  Search,
  X,
} from "lucide-react";
import "./feed-library.css";
import { PublisherLink } from "./PublisherLink";

type Channel = {
  title: string;
  url: string;
  format: string;
  topics: string[];
  newestItem: string;
};
type Catalog = {
  checkedOn: string;
  topics: string[];
  channels: Channel[];
  families: Record<string, string[]>;
};
type Subscription = {
  id: number;
  url: string;
  edition: boolean;
  folders: string[][];
};
type Preview = {
  cached: boolean;
  headlines: {
    title: string;
    published: number | null;
    excerpt: string;
    url: string | null;
  }[];
};

function PreviewHeadlines({ channel }: { channel: Channel }) {
  const [preview, setPreview] = useState<Preview | null>(null);
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let active = true;
    setError("");
    setPreview(null);
    invoke<Preview>("preview_channel", { url: channel.url })
      .then((value) => {
        if (active) setPreview(value);
      })
      .catch((e) => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, [channel.url, attempt]);
  return (
    <div className="headlinePreview" aria-label={`Preview of ${channel.title}`}>
      <p className="feedAddress">{channel.url}</p>
      {error ? (
        <div role="status">
          {error}{" "}
          <button
            className="textAction"
            onClick={() => setAttempt((n) => n + 1)}
          >
            Retry preview
          </button>
        </div>
      ) : !preview ? (
        <p role="status">
          <LoaderCircle size={14} className="spin" /> Loading headlines…
        </p>
      ) : (
        <>
          <h4>
            {preview.cached
              ? "Headlines on this device"
              : "Latest from the publisher"}
          </h4>
          {preview.headlines.length === 0 ? (
            <p>The publisher returned an empty feed.</p>
          ) : (
            <ol>
              {preview.headlines.map((item, i) => (
                <li key={i}>
                  {item.published !== null && (
                    <time>
                      {new Date(item.published * 1000).toLocaleDateString(
                        undefined,
                        { month: "short", day: "numeric", year: "numeric" },
                      )}
                    </time>
                  )}
                  <strong>
                    {item.url ? (
                      <PublisherLink
                        url={item.url}
                        title={item.title}
                        headline
                      />
                    ) : (
                      item.title
                    )}
                  </strong>
                  {item.excerpt && <p>{item.excerpt}</p>}
                </li>
              ))}
            </ol>
          )}
        </>
      )}
    </div>
  );
}

type Props = {
  target: { topic: string; url: string } | null;
  feeds: Subscription[];
  saving: boolean;
  onSubscribe: (topic: string, url: string | null) => void;
  onRead: (feed: number) => void;
  onBack: () => void;
};

export function FeedLibrary({
  target,
  feeds,
  saving,
  onSubscribe,
  onRead,
  onBack,
}: Props) {
  const [catalog, setCatalog] = useState<Catalog | null>(null);
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);
  const [chosen, setChosen] = useState(target?.topic ?? "");
  const targetRow = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (catalog && target)
      targetRow.current?.scrollIntoView({ block: "nearest" });
  }, [catalog, target]);
  const [query, setQuery] = useState("");
  const [expanded, setExpanded] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    setError("");
    invoke<Catalog>("feed_catalog")
      .then((value) => {
        if (active) setCatalog(value);
      })
      .catch((e) => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, [attempt]);
  const subscribed = useMemo(
    () => new Map(feeds.filter((f) => !f.edition).map((f) => [f.url, f])),
    [feeds],
  );
  const packs = useMemo(() => {
    if (!catalog) return [];
    const term = query.trim().toLowerCase();
    return catalog.topics
      .map((name) => {
        const all = catalog.channels
          .filter((c) => c.topics.includes(name))
          .sort((a, b) => a.title.localeCompare(b.title));
        const visible = name.toLowerCase().includes(term)
          ? all
          : all.filter((c) =>
              (c.title + " " + c.url).toLowerCase().includes(term),
            );
        return { name, all, visible };
      })
      .filter((p) => p.visible.length);
  }, [catalog, query]);
  const pack = packs.find((p) => p.name === chosen) ?? packs[0];
  const joined = pack?.all.filter((c) => subscribed.has(c.url)).length ?? 0;
  const filed = Boolean(
    pack &&
    pack.all.every((c) =>
      subscribed
        .get(c.url)
        ?.folders.some((f) => f.length === 1 && f[0] === pack.name),
    ),
  );
  function selectPack(name: string) {
    setChosen(name);
    setExpanded(null);
  }
  return (
    <main className="discovery">
      <header className="discoveryHead">
        <div>
          <h1>Feed library</h1>
          <p>
            {catalog
              ? `${catalog.topics.length} topic packs · ${catalog.channels.length} channels`
              : "Opening the catalog…"}
          </p>
        </div>
        <button className="button plain" onClick={onBack}>
          <ArrowLeft size={14} />{" "}
          {target ? "Back to results" : "Back to reader"}
        </button>
      </header>
      {error ? (
        <div className="catalogMessage" role="alert">
          {error}{" "}
          <button
            className="textAction"
            onClick={() => setAttempt((v) => v + 1)}
          >
            Retry
          </button>
        </div>
      ) : (
        catalog && (
          <div className="catalogBody">
            <section className="packNav" aria-label="Topic packs">
              <h2>Topic packs</h2>
              <label className="catalogSearch">
                <Search size={15} />
                <input
                  aria-label="Search packs or channels"
                  placeholder="Find a pack or channel"
                  value={query}
                  onChange={(e) => {
                    setQuery(e.target.value);
                    setExpanded(null);
                  }}
                />
                {query && (
                  <button
                    className="bare"
                    aria-label="Clear catalog search"
                    onClick={() => setQuery("")}
                  >
                    <X size={14} />
                  </button>
                )}
              </label>
              <div className="packList">
                {["Technology", "Health", "Science"].map((family) => {
                  const members = packs.filter((p) =>
                    catalog.families[family]?.includes(p.name),
                  );
                  return (
                    members.length > 0 && (
                      <section key={family}>
                        <h3 className="packFamily">{family}</h3>
                        {members.map((p) => (
                          <button
                            key={p.name}
                            className="packRow"
                            aria-current={
                              pack?.name === p.name ? "true" : undefined
                            }
                            onClick={() => selectPack(p.name)}
                          >
                            <span>{p.name}</span>
                            <small>{p.visible.length}</small>
                          </button>
                        ))}
                      </section>
                    )
                  );
                })}
              </div>
              <p className="packImportHint">
                More topics are in the optional-packs folder beside Wire. Choose
                Import OPML to add one.
              </p>
            </section>
            {pack ? (
              <section
                className="packDetail"
                key={pack.name}
                aria-label={pack.name + " topic pack"}
              >
                <header className="packHeader">
                  <div className="packLine">
                    <LibraryBig size={21} />
                    <span>Topic pack</span>
                  </div>
                  <h2>{pack.name}</h2>
                  <div className="packActions">
                    <span>
                      {pack.all.length}{" "}
                      {pack.all.length === 1 ? "channel" : "channels"} ·{" "}
                      {joined} subscribed
                    </span>
                    <button
                      className="button packSubscribe"
                      disabled={saving || filed}
                      onClick={() => onSubscribe(pack.name, null)}
                    >
                      {filed ? <Check size={16} /> : <ListPlus size={16} />}
                      {filed
                        ? "Pack subscribed"
                        : joined === pack.all.length
                          ? "Add pack to folders"
                          : "Subscribe to pack"}
                    </button>
                  </div>
                </header>
                <div className="channelHeading">
                  <h3>Channels</h3>
                  <span>Catalog checked {catalog.checkedOn}</span>
                </div>
                {pack.visible.map((channel) => {
                  const subscription = subscribed.get(channel.url),
                    open = channel.url === expanded;
                  return (
                    <div
                      ref={channel.url === target?.url ? targetRow : undefined}
                      className={
                        "catalogChannel" +
                        (open ? " expanded" : "") +
                        (channel.url === target?.url ? " targeted" : "")
                      }
                      key={channel.url}
                    >
                      <div className="channelRow">
                        <button
                          className="previewToggle"
                          aria-label={`Preview ${channel.title}`}
                          aria-expanded={open}
                          onClick={() => setExpanded(open ? null : channel.url)}
                        >
                          {open ? (
                            <ChevronDown size={16} />
                          ) : (
                            <ChevronRight size={16} />
                          )}
                          <span>
                            <strong>{channel.title}</strong>
                            <small>
                              {new URL(channel.url).hostname} · {channel.format}
                            </small>
                          </span>
                        </button>
                        {subscription ? (
                          <button
                            className="subAction subscribed"
                            onClick={() => onRead(subscription.id)}
                            aria-label={`Read stories from ${channel.title}`}
                          >
                            <BookOpen size={14} /> Read stories{" "}
                            <ArrowRight size={12} />
                          </button>
                        ) : (
                          <button
                            className="subAction"
                            aria-label={`Subscribe to ${channel.title}`}
                            disabled={saving}
                            onClick={() => onSubscribe(pack.name, channel.url)}
                          >
                            <Plus size={14} /> Subscribe
                          </button>
                        )}
                      </div>
                      {open && <PreviewHeadlines channel={channel} />}
                    </div>
                  );
                })}
              </section>
            ) : (
              <div className="catalogMessage">
                <Search size={24} />
                <h2>No matching packs or channels</h2>
                <button className="textAction" onClick={() => setQuery("")}>
                  Show all topic packs
                </button>
              </div>
            )}
          </div>
        )
      )}
    </main>
  );
}
