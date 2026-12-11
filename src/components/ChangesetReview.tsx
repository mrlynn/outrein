import { useEffect, useState } from "react";
import { Box, Button, Checkbox, Typography } from "@mui/material";
import type { ChangesetDecision, ChangesetView } from "../api";

interface Props {
  review: ChangesetView;
  disabled?: boolean;
  onDecide: (decision: ChangesetDecision) => void;
}

function counts(view: ChangesetView): string {
  const files = view.files.length;
  return `${files} file${files === 1 ? "" : "s"}  +${view.additions}  −${view.deletions}`;
}

/** One combined review of the edits a turn staged, or a bake-off patch. */
export function ChangesetReview({ review, disabled, onDecide }: Props) {
  const [picked, setPicked] = useState<Record<string, number[]>>({});
  const pending = review.status === "pending";

  useEffect(() => {
    const next: Record<string, number[]> = {};
    for (const file of review.files) {
      next[file.path] = file.hunks.map((h) => h.index);
    }
    setPicked(next);
  }, [review.id, review.status]);

  const toggle = (path: string, index: number, on: boolean) => {
    setPicked((cur) => {
      const have = new Set(cur[path] ?? []);
      if (on) have.add(index);
      else have.delete(index);
      return { ...cur, [path]: [...have].sort((a, b) => a - b) };
    });
  };

  const selection = (): ChangesetDecision => ({
    files: review.files.map((file) => ({
      path: file.path,
      applyHunks: picked[file.path] ?? [],
    })),
  });

  const applyAll = (): ChangesetDecision => ({
    files: review.files.map((file) => ({
      path: file.path,
      applyHunks: file.hunks.map((h) => h.index),
    })),
  });

  return (
    <Box
      sx={{
        mx: 2,
        mb: 1,
        border: "0.5px solid var(--oh-separator)",
        borderRadius: "10px",
        bgcolor: "var(--oh-fill)",
        maxHeight: 360,
        overflow: "auto",
      }}
    >
      <Box sx={{ display: "flex", alignItems: "center", gap: 1, px: 1.5, py: 1, position: "sticky", top: 0, bgcolor: "var(--oh-fill)", zIndex: 1 }}>
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Typography sx={{ fontSize: 13, fontWeight: 600 }}>
            {pending ? "Review changes" : `Changes ${review.status}`}
          </Typography>
          <Typography sx={{ fontSize: 11, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>
            {counts(review)}
            {review.verifyCommand ? ` · verify: ${review.verifyCommand}` : ""}
          </Typography>
        </Box>
        {pending && (
          <>
            <Button size="small" disabled={disabled} onClick={() => onDecide({ files: [] })}>
              Reject
            </Button>
            <Button size="small" disabled={disabled} onClick={() => onDecide(selection())}>
              Apply selection
            </Button>
            <Button size="small" variant="contained" disabled={disabled} onClick={() => onDecide(applyAll())}>
              Apply all
            </Button>
          </>
        )}
      </Box>
      {review.verifyOutput && (
        <Typography
          sx={{
            mx: 1.5,
            mb: 1,
            fontSize: 12,
            whiteSpace: "pre-wrap",
            color: review.verifyOk ? "var(--oh-green)" : "var(--oh-red)",
          }}
        >
          {review.verifyOutput}
        </Typography>
      )}
      {review.files.map((file) => (
        <Box key={file.path} sx={{ px: 1.5, pb: 1.25 }}>
          <Box sx={{ display: "flex", alignItems: "baseline", gap: 1 }}>
            <Typography sx={{ fontSize: 12, fontFamily: "var(--oh-mono)", fontWeight: 600 }}>{file.path}</Typography>
            <Typography sx={{ fontSize: 11, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>
              +{file.additions} −{file.deletions}
              {file.deleted ? " · delete" : file.existed ? "" : " · new"}
              {file.status !== "pending" ? ` · ${file.status}` : ""}
            </Typography>
            {pending && (
              <Button
                size="small"
                disabled={disabled}
                onClick={() =>
                  setPicked((cur) => ({
                    ...cur,
                    [file.path]: (cur[file.path] ?? []).length ? [] : file.hunks.map((h) => h.index),
                  }))
                }
                sx={{ ml: "auto", minWidth: 0, fontSize: 11 }}
              >
                {(picked[file.path] ?? []).length ? "Reject file" : "Keep file"}
              </Button>
            )}
          </Box>
          {file.hunks.map((hunk) => (
            <Box key={hunk.index} sx={{ display: "flex", gap: 0.5, alignItems: "flex-start", mt: 0.5 }}>
              {pending && (
                <Checkbox
                  size="small"
                  disabled={disabled}
                  checked={(picked[file.path] ?? []).includes(hunk.index)}
                  onChange={(e) => toggle(file.path, hunk.index, e.target.checked)}
                  sx={{ p: 0.25 }}
                  slotProps={{ input: { "aria-label": `Apply hunk ${hunk.index} of ${file.path}` } }}
                />
              )}
              <Box sx={{ minWidth: 0, flex: 1 }}>
                <Typography sx={{ fontSize: 11, fontFamily: "var(--oh-mono)", color: "var(--oh-label-2)" }}>
                  {hunk.header} +{hunk.additions} −{hunk.deletions}
                </Typography>
                <Typography
                  component="pre"
                  sx={{
                    m: 0,
                    fontSize: 11,
                    fontFamily: "var(--oh-mono)",
                    whiteSpace: "pre-wrap",
                    wordBreak: "break-word",
                  }}
                >
                  {hunk.body || file.unified}
                </Typography>
              </Box>
            </Box>
          ))}
        </Box>
      ))}
    </Box>
  );
}
