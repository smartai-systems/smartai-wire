import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowRight,
  BookOpen,
  Database,
  LibraryBig,
  Info,
  LoaderCircle,
  Rss,
  Search,
} from "lucide-react";

type Kind = "channel" | "feed" | "story";
export type SearchHit = {
  kind: Kind;
  key: string;
  title: string;
  detail: string;
  topic: string | null;
  feedId: number | null;
  savedOnly: boolean;
};
const scopes = [
  ["all", "Everything"],
  ["channel", "Catalog channels"],
  ["feed", "My feeds"],
  ["story", "Downloaded stories"],
] as const;
const labels = {
  channel: "Catalog channel",
  feed: "My feed",
  story: "Downloaded story",
};
const icons = { channel: LibraryBig, feed: Rss, story: BookOpen };
const examples = [
  "How the brain forms memories",
  "Exploring distant planets",
  "Learning to write software",
];

export function SemanticSearch({
  active,
  revision,
  onOpen,
}: {
  active: boolean;
  revision: number;
  onOpen: (hit: SearchHit, details?: boolean) => void;
}) {
  const [input, setInput] = useState("");
  const [request, setRequest] = useState({ query: "", attempt: 0 });
  const [scope, setScope] = useState<"all" | Kind>("all");
  const [response, setResponse] = useState<{
    request: typeof request;
    scope: typeof scope;
    revision: number;
    hits: SearchHit[];
    error: string;
  } | null>(null);
  const busy =
    response?.request !== request ||
    response.scope !== scope ||
    response.revision !== revision;
  const results = response?.hits ?? [];
  const error = response?.error;

  useEffect(() => {
    if (!active || !request.query) return;
    let live = true;
    invoke<SearchHit[]>("semantic_search", {
      query: request.query,
      kind: scope,
    })
      .then((hits) => {
        if (live) setResponse({ request, scope, revision, hits, error: "" });
      })
      .catch((err) => {
        if (live)
          setResponse({
            request,
            scope,
            revision,
            hits: [],
            error: String(err),
          });
      });
    return () => {
      live = false;
    };
  }, [active, revision, request, scope]);

  function search(text: string) {
    setInput(text);
    setRequest((current) => ({
      query: text.trim(),
      attempt: current.attempt + 1,
    }));
  }

  if (!active) return null;
  return (
    <main className="discovery semanticDesk">
      <header className="discoveryHead">
        <div>
          <h1>Semantic search</h1>
          <p>Find channels, subscriptions and downloaded stories by meaning.</p>
        </div>
        <span className="localSearch">
          <Database size={14} /> On this device
        </span>
      </header>
      <div className="semanticBody">
        <form
          className="meaningForm"
          onSubmit={(e) => {
            e.preventDefault();
            search(input);
          }}
        >
          <Search size={20} aria-hidden="true" />
          <input
            autoFocus
            aria-label="Search by meaning"
            placeholder="Describe a topic in your own words"
            value={input}
            maxLength={512}
            onChange={(e) => setInput(e.target.value)}
          />
          <button className="button primary" disabled={!input.trim()}>
            Search
          </button>
        </form>
        <div className="meaningScopes" role="group" aria-label="Search scope">
          {scopes.map(([id, name]) => (
            <button
              key={id}
              aria-pressed={scope === id}
              onClick={() => setScope(id)}
            >
              {name}
            </button>
          ))}
        </div>
        {!request.query ? (
          <section className="meaningExamples">
            <h2>Try a search</h2>
            {examples.map((example) => (
              <button key={example} onClick={() => search(example)}>
                {example}
                <ArrowRight size={15} />
              </button>
            ))}
          </section>
        ) : busy ? (
          <p className="meaningStatus" role="status">
            <LoaderCircle className="spin" size={17} /> Updating the local index
            and finding matches…
          </p>
        ) : error ? (
          <div className="meaningStatus" role="alert">
            {error}{" "}
            <button
              className="textAction"
              onClick={() => search(request.query)}
            >
              Retry
            </button>
          </div>
        ) : (
          <>
            <div className="meaningCount" role="status">
              {results.length
                ? `Top ${results.length} ${results.length === 1 ? "match" : "matches"}`
                : "No matches"}{" "}
              for “{request.query}”
            </div>
            {!results.length && (
              <p className="meaningHint">
                {scope === "story"
                  ? "Refresh a subscribed feed to download stories, or try a different description."
                  : scope === "feed"
                    ? "Subscribe to a channel or import an OPML file to search your feeds."
                    : "Try a different description or search another scope."}
              </p>
            )}
            <div className="meaningResults">
              {results.map((hit) => {
                const Icon = icons[hit.kind];
                return (
                  <div key={hit.kind + hit.key} className="storyLine">
                  <button
                    className="meaningHit"
                    onClick={() => onOpen(hit)}
                  >
                    <Icon size={18} aria-hidden="true" />
                    <span>
                      <small>{labels[hit.kind]}</small>
                      <strong>{hit.title}</strong>
                      <span>{hit.detail}</span>
                    </span>
                    <ArrowRight size={16} />
                  </button>
                  {hit.kind === "story" && <button className="storyInfo" title="Story information and saved text"
                    aria-label={`Story information for ${hit.title}`} onClick={() => onOpen(hit, true)}>
                    <Info size={17} />
                  </button>}
                  </div>
                );
              })}
            </div>
          </>
        )}
      </div>
    </main>
  );
}
