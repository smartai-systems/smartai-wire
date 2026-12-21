import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ArrowRight, BookOpen, ChevronDown } from "lucide-react";

import { Info } from "lucide-react";
type Story = {
  mediaKind: string | null;
  id: number;
  feed: number;
  title: string;
  publisher: string;
  url: string | null;
};
type Coverage = {
  name: string;
  current: number;
  previous: number;
  examples: Story[];
};
type Briefing = {
  activity: number[];
  stories: number;
  previous: number;
  sources: number;
  subjects: Coverage[];
  places: Coverage[];
  latest: Story[];
};
type Props = {
  revision: number;
  onRead: (s: Story, details?: boolean) => void;
  onPreview: () => void;
  onAdd: () => void;
  onBrowse: () => void;
  onImport: () => void;
};
function Headlines({
  items,
  onRead,
}: {
  items: Story[];
  onRead: Props["onRead"];
}) {
  return (
    <ul className="briefStories">
      {items.map((s) => (
        <li key={s.id}>
          <button title="Open original in browser" onClick={() => onRead(s)}>
            <span>{s.publisher}</span>
            {s.title}{" "}
            {s.mediaKind && (
              <small className="mediaLabel">
                {s.mediaKind === "file" ? "Attachment" : s.mediaKind}
              </small>
            )}
          </button>
          <button className="storyInfo" aria-label={`Story information for ${s.title}`}
            title="Story information and saved text" onClick={() => onRead(s, true)}>
            <Info size={17} />
          </button>
        </li>
      ))}
    </ul>
  );
}
function Groups({
  rows,
  onRead,
  compare = false,
}: {
  rows: Coverage[];
  onRead: Props["onRead"];
  compare?: boolean;
}) {
  return (
    <div>
      {rows.map((g) => (
        <details className="briefGroup" key={g.name}>
          <summary>
            <ChevronDown size={14} />
            <strong>{g.name}</strong>
            <small>
              {g.current} {g.current === 1 ? "story" : "stories"}
              {compare &&
                ` · ${g.current - g.previous > 0 ? "+" : ""}${g.current - g.previous} vs prior week`}
            </small>
          </summary>
          <Headlines items={g.examples} onRead={onRead} />
        </details>
      ))}
    </div>
  );
}
export function FrontPage({
  revision,
  onRead,
  onBrowse,
  onImport,
  onPreview,
  onAdd,
}: Props) {
  const [data, setData] = useState<Briefing | null>(null),
    [error, setError] = useState(""),
    [retry, setRetry] = useState(0);
  useEffect(() => {
    let live = true;
    setError("");
    invoke<Briefing>("local_briefing")
      .then((d) => {
        if (live) setData(d);
      })
      .catch((e) => {
        if (live) setError(String(e));
      });
    return () => {
      live = false;
    };
  }, [revision, retry]);
  return (
    <main className="frontPage">
      <header>
        <div className="eyebrow">SmartAI Wire · Personal edition</div>
        <h1>Your front page</h1>
        <p>Coverage from your downloaded feeds over the past seven days.</p>
        <div className="sourceActions">
          <button className="button" onClick={onAdd}>
            Add feed by URL
          </button>
          <button className="button" onClick={onPreview}>
            Preview a channel with media
          </button>
        </div>
      </header>
      {error ? (
        <p role="alert">
          {error} <button onClick={() => setRetry((r) => r + 1)}>Retry</button>
        </p>
      ) : !data ? (
        <p role="status">Opening your local briefing…</p>
      ) : data.stories === 0 ? (
        <section className="briefEmpty">
          <BookOpen size={28} />
          <h2>Your week in headlines starts here</h2>
          <p>
            Subscribe to a feed and refresh to download recent stories. Your
            front page takes shape as they arrive.
          </p>
          <button className="button primary" onClick={onBrowse}>
            Browse topic packs <ArrowRight size={15} />
          </button>{" "}
          <button className="button" onClick={onImport}>
            Import subscriptions
          </button>
        </section>
      ) : (
        <>
          <div className="briefStats">
            <strong>{data.stories.toLocaleString()}</strong>{" "}
            {data.stories === 1 ? "story" : "stories"} <span>from</span>{" "}
            <strong>{data.sources}</strong>{" "}
            {data.sources === 1 ? "feed" : "feeds"}
            <figure className="briefActivity">
              <figcaption>Daily volume</figcaption>
              <svg
                viewBox="0 0 84 32"
                width="84"
                height="32"
                role="img"
                aria-label={
                  "Stories per 24 hours, oldest to newest: " +
                  data.activity.join(", ")
                }
              >
                {data.activity.map((n, i) => {
                  const height = n
                    ? Math.max(2, (30 * n) / Math.max(1, ...data.activity))
                    : 1;
                  return (
                    <rect
                      key={i}
                      x={12 * i}
                      y={32 - height}
                      width="9"
                      height={height}
                      rx="1"
                      fill={n ? "var(--accent)" : "var(--line)"}
                    >
                      <title>
                        {i === 6 ? "Last 24 hours" : 6 - i + " days ago"} · {n}{" "}
                        {n === 1 ? "story" : "stories"}
                      </title>
                    </rect>
                  );
                })}
              </svg>
            </figure>
          </div>
          <div className="briefColumns">
            <section>
              <h2>Top headlines</h2>
              <Headlines items={data.latest} onRead={onRead} />
            </section>
            <div>
              <section>
                <h2>Topics in the headlines</h2>
                <p>
                  {data.previous
                    ? "Ranked by change in headline mentions from the previous seven days."
                    : "Ranked by headline mentions. A weekly comparison appears when earlier stories are available."}
                </p>
                {data.subjects.length ? (
                  <Groups
                    rows={data.subjects}
                    compare={data.previous > 0}
                    onRead={onRead}
                  />
                ) : (
                  <p>No tracked subjects appeared in recent headlines.</p>
                )}
              </section>
              <section>
                <h2>Places mentioned</h2>
                <p>
                  Country and region names, including selected cities, found in
                  headlines.
                </p>
                {data.places.length ? (
                  <Groups rows={data.places} onRead={onRead} />
                ) : (
                  <p>No tracked places appeared in recent headlines.</p>
                )}
              </section>
            </div>
          </div>
        </>
      )}
    </main>
  );
}
