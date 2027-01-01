import { User } from "lucide-react";
import { useEffect, useState } from "react";
import { fetchAttachmentBlob } from "@/lib/api";
import { cn } from "@/lib/utils";

const thumbUrlCache = new Map<number, string>();
const thumbPromiseCache = new Map<number, Promise<string | null>>();

function loadThumbUrl(attachmentId: number): Promise<string | null> {
  const cached = thumbUrlCache.get(attachmentId);
  if (cached) return Promise.resolve(cached);

  const pending = thumbPromiseCache.get(attachmentId);
  if (pending) return pending;

  const next = fetchAttachmentBlob(attachmentId, "thumb")
    .then((blob) => {
      const url = URL.createObjectURL(blob);
      thumbUrlCache.set(attachmentId, url);
      thumbPromiseCache.delete(attachmentId);
      return url;
    })
    .catch(() => {
      thumbPromiseCache.delete(attachmentId);
      return null;
    });

  thumbPromiseCache.set(attachmentId, next);
  return next;
}

export function invalidateEntityAvatarCache(attachmentId?: number | null) {
  if (typeof attachmentId === "number") {
    const existing = thumbUrlCache.get(attachmentId);
    if (existing) {
      URL.revokeObjectURL(existing);
      thumbUrlCache.delete(attachmentId);
    }
    thumbPromiseCache.delete(attachmentId);
    return;
  }
  for (const url of thumbUrlCache.values()) {
    URL.revokeObjectURL(url);
  }
  thumbUrlCache.clear();
  thumbPromiseCache.clear();
}

export function useAttachmentThumbUrl(attachmentId?: number | null): string | null {
  const [url, setUrl] = useState<string | null>(() =>
    typeof attachmentId === "number" ? (thumbUrlCache.get(attachmentId) ?? null) : null,
  );

  useEffect(() => {
    if (typeof attachmentId !== "number" || attachmentId <= 0) {
      setUrl(null);
      return;
    }
    const cached = thumbUrlCache.get(attachmentId);
    if (cached) {
      setUrl(cached);
      return;
    }
    let alive = true;
    void loadThumbUrl(attachmentId).then((resolved) => {
      if (alive) setUrl(resolved);
    });
    return () => {
      alive = false;
    };
  }, [attachmentId]);

  return url;
}

export function EntityAvatar({
  name,
  avatarName,
  avatarAttachmentId,
  sizeClass = "size-6",
  iconClass = "h-3.5 w-3.5",
  className,
  title,
  alt,
}: {
  name?: string | null;
  avatarName?: string | null;
  avatarAttachmentId?: number | null;
  sizeClass?: string;
  iconClass?: string;
  className?: string;
  title?: string;
  alt?: string;
}) {
  const [imgFailed, setImgFailed] = useState(false);
  const blobUrl = useAttachmentThumbUrl(avatarAttachmentId);

  useEffect(() => {
    setImgFailed(false);
  }, [avatarAttachmentId, avatarName]);

  const effectiveAlt = alt ?? name ?? "";
  const effectiveTitle = title ?? name ?? undefined;

  if (blobUrl && !imgFailed) {
    return (
      <img
        src={blobUrl}
        alt={effectiveAlt}
        title={effectiveTitle}
        onError={() => setImgFailed(true)}
        className={cn(
          sizeClass,
          "shrink-0 rounded-full border border-border bg-white object-cover",
          className,
        )}
      />
    );
  }

  if (avatarName && avatarName !== "default" && !imgFailed) {
    return (
      <img
        src={`/avatars/${avatarName}`}
        alt={effectiveAlt}
        title={effectiveTitle}
        onError={() => setImgFailed(true)}
        className={cn(
          sizeClass,
          "shrink-0 rounded-full border border-border bg-white object-cover",
          className,
        )}
      />
    );
  }

  return (
    <span
      title={effectiveTitle}
      aria-label={effectiveAlt || undefined}
      className={cn(
        sizeClass,
        "inline-flex shrink-0 items-center justify-center rounded-full border border-border bg-muted text-muted-foreground",
        className,
      )}
    >
      <User className={iconClass} />
    </span>
  );
}
