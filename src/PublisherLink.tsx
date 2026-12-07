import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ArrowUpRight } from "lucide-react";

export function PublisherLink({
  url,
  title,
  headline = false,
  compact = false,
}: {
  url: string;
  title: string;
  headline?: boolean;
  compact?: boolean;
}) {
  const [error, setError] = useState("");
  function launch(e: React.MouseEvent<HTMLAnchorElement>) {
    e.preventDefault();
    setError("");
    void invoke("open_publisher", { url }).catch((e) => setError(String(e)));
  }
  return (
    <span className="publisherAction">
      <a
        className={
          headline
            ? "publisherHeadline"
            : compact
              ? "publisherShortcut"
              : "button primary"
        }
        href={url}
        aria-label={`Open ${title} in browser`}
        title={`Open in default browser · ${url}`}
        onClick={launch}
        onAuxClick={(e) => {
          if (e.button === 1) launch(e);
        }}
      >
        {headline ? title : compact ? null : "Open in browser"}
        <ArrowUpRight size={15} aria-hidden="true" />
      </a>
      {error && <small role="alert">{error}</small>}
    </span>
  );
}
