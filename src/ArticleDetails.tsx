import { useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { PublisherLink, publisherUrl } from "./PublisherLink";
import { useAutoLoadMedia } from "./MediaPreference";
import "./article-details.css";

type Asset = {
  url: string;
  kind: "image" | "audio" | "video" | "file";
  title: string | null;
  caption: string | null;
  attributionLinks: [string, string][];
  credits: string[];
  rights: string | null;
  rightsUrl: string | null;
  license: string | null;
  licenseUrl: string | null;
};
export type Metadata = {
  storyTags: string[];
  channelTags: string[];
  authors: string[];
  language: string | null;
  storyRights: string | null;
  channelRights: string | null;
  media: Asset[];
};

function MediaFigure({ asset, autoLoad }: { asset: Asset; autoLoad: boolean }) {
  const [state, setState] = useState<"idle" | "loading" | "failed">(
    autoLoad ? "loading" : "idle",
  );
  const source = publisherUrl(asset.url);
  if (!source) return null;
  const host = source.hostname;
  const preview = new URL(convertFileSrc("preview", "wire-media"));
  preview.searchParams.set("kind", asset.kind);
  preview.searchParams.set("url", source.href);
  const name =
    asset.title ||
    {
      image: "Publisher image",
      audio: "Audio recording",
      video: "Publisher video",
      file: "Attachment",
    }[asset.kind];
  const fail = () => setState("failed");
  return (
    <figure className="feedMedia">
      {asset.kind !== "file" &&
        (state === "loading" ? (
          asset.kind === "image" ? (
            <img
              src={preview.href}
              alt={name}
              referrerPolicy="no-referrer"
              onError={fail}
            />
          ) : asset.kind === "audio" ? (
            <audio
              src={preview.href}
              controls
              preload="metadata"
              aria-label={name}
              onError={fail}
            />
          ) : (
            <video
              src={preview.href}
              controls
              playsInline
              preload="metadata"
              aria-label={name}
              onError={fail}
            />
          )
        ) : (
          <div className="mediaWell">
            {state === "failed" && (
              <span role="status">Media unavailable from {host}.</span>
            )}
            <button
              type="button"
              className="button"
              onClick={() => setState("loading")}
            >
              {state === "failed" ? "Retry" : "Load"} {asset.kind} from {host}
            </button>
          </div>
        ))}
      <figcaption>
        <strong>{name}</strong>
        {asset.caption && <span>{asset.caption}</span>}
        {asset.attributionLinks.map(([label, url], i) => (
          <PublisherLink key={i} url={url} title={label} headline />
        ))}
        {asset.credits.length > 0 && <span>{asset.credits.join(" · ")}</span>}
        {asset.rightsUrl ? (
          <PublisherLink
            url={asset.rightsUrl}
            title={asset.rights || "Rights notice"}
            headline
          />
        ) : (
          asset.rights && <span>{asset.rights}</span>
        )}
        {asset.licenseUrl ? (
          <PublisherLink
            url={asset.licenseUrl}
            title={asset.license || "Media license"}
            headline
          />
        ) : (
          asset.license && <span>{asset.license}</span>
        )}
        <PublisherLink url={asset.url} title="Original media" headline />
      </figcaption>
    </figure>
  );
}

export function ArticleDetails({
  metadata: m,
  onTag,
  activeTag,
}: {
  metadata: Metadata;
  onTag: (tag: string) => void;
  activeTag?: string | null;
}) {
  const autoLoad = useAutoLoadMedia();
  const [expanded, setExpanded] = useState(false);
  const figure = (asset: Asset) => (
    <MediaFigure
      key={JSON.stringify([asset.url, autoLoad])}
      asset={asset}
      autoLoad={autoLoad}
    />
  );
  function topics(label: string, values: string[]) {
    return (
      values.length > 0 && (
        <div className="topicLine">
          <span>{label}</span>
          <div>
            {values.map((tag) => (
              <button
                type="button"
                className="topicChip"
                key={tag}
                aria-pressed={activeTag?.toLowerCase() === tag.toLowerCase()}
                title={"Filter downloaded stories by " + tag}
                onClick={() => onTag(tag)}
              >
                {tag}
              </button>
            ))}
          </div>
        </div>
      )
    );
  }
  return (
    <div className="feedDetails">
      {(m.authors.length > 0 || m.language) && (
        <div className="feedByline">
          {[m.authors.length > 0 && "By " + m.authors.join(", "), m.language]
            .filter(Boolean)
            .join(" · ")}
        </div>
      )}
      {m.media.slice(0, 1).map(figure)}
      {m.media.length > 1 && (
        <details onToggle={(e) => setExpanded(e.currentTarget.open)}>
          <summary>More media ({m.media.length - 1})</summary>
          {expanded && m.media.slice(1).map(figure)}
        </details>
      )}
      {topics("Story topics", m.storyTags)}
      {topics("Channel topics", m.channelTags)}
      {m.storyRights && <small>Story rights · {m.storyRights}</small>}
      {m.channelRights && <small>Channel rights · {m.channelRights}</small>}
    </div>
  );
}
