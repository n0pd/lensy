import { useEffect } from "react";
import { convertFileSrc } from "@tauri-apps/api/tauri";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { PhotoSummary } from "../types/photo";
import { Button } from "./ui/button";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "./ui/dialog";

interface PhotoDetailModalProps {
  photo: PhotoSummary;
  onClose: () => void;
  onNavigate?: (direction: 'prev' | 'next') => void;
  hasPrev?: boolean;
  hasNext?: boolean;
}

export function PhotoDetailModal({
  photo,
  onClose,
  onNavigate,
  hasPrev = false,
  hasNext = false,
}: PhotoDetailModalProps) {
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        onClose();
      } else if (e.key === "ArrowLeft" && hasPrev && onNavigate) {
        onNavigate('prev');
      } else if (e.key === "ArrowRight" && hasNext && onNavigate) {
        onNavigate('next');
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [onClose, onNavigate, hasPrev, hasNext]);

  const formatFileSize = (bytes: number | null): string => {
    if (bytes === null) return "Unknown";
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  };

  return (
    <Dialog open={true} onOpenChange={onClose}>
      <DialogContent className="max-w-4xl max-h-[90vh] overflow-y-auto">
        <DialogHeader>
          <DialogTitle className="flex items-center justify-between">
            <span>{photo.filename}</span>
            <div className="flex items-center gap-2">
              {onNavigate && (
                <>
                  <Button
                    variant="ghost"
                    size="icon"
                    onClick={() => onNavigate('prev')}
                    disabled={!hasPrev}
                    title="前の写真 (←)"
                  >
                    <ChevronLeft className="h-4 w-4" />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon"
                    onClick={() => onNavigate('next')}
                    disabled={!hasNext}
                    title="次の写真 (→)"
                  >
                    <ChevronRight className="h-4 w-4" />
                  </Button>
                </>
              )}
            </div>
          </DialogTitle>
        </DialogHeader>

        <div className="space-y-4">
          <div className="relative w-full">
            <img
              src={convertFileSrc(photo.filepath)}
              alt={photo.filename}
              className="w-full h-auto rounded-lg"
            />
          </div>

          <div className="grid grid-cols-2 gap-4 text-sm">
            <div>
              <div className="font-semibold text-muted-foreground">撮影日時</div>
              <div>{new Date(photo.taken_at).toLocaleString("ja-JP")}</div>
            </div>

            {photo.metadata.width && photo.metadata.height && (
              <div>
                <div className="font-semibold text-muted-foreground">解像度</div>
                <div>{photo.metadata.width} × {photo.metadata.height}</div>
              </div>
            )}

            <div>
              <div className="font-semibold text-muted-foreground">ファイルサイズ</div>
              <div>{formatFileSize(photo.metadata.filesize)}</div>
            </div>

            <div className="col-span-2">
              <div className="font-semibold text-muted-foreground">ファイルパス</div>
              <div className="text-xs break-all">{photo.filepath}</div>
            </div>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
