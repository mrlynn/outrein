import { useEffect, useMemo, useRef, useState } from "react";
import { Box, Button, InputBase, Typography } from "@mui/material";
import LockIcon from "@mui/icons-material/LockOutlined";
import { Page } from "./learn";
import { CARD_SX } from "../ui/surfaces";
import { recipeIcon } from "./RecipesGallery";
import {
  composeStarterMessage,
  recipeCanRun,
  recipeDuration,
  recipeOrigin,
  recipeOutcome,
  recipeStages,
  recipeStarters,
  recipeSummary,
  runTitleFromStarter,
  starterParams,
} from "../recipes/guide";
import type { RecipeInfo, RecipeStarter } from "../recipes/types";

export function RecipeOverview({
  recipe,
  initialStarterId,
  initialValues,
  onBack,
  onBegin,
  onPreview,
  onDuplicate,
  onDelete,
  onOpenFolder,
  onRename,
  onEdit,
}: {
  recipe: RecipeInfo;
  initialStarterId?: string | null;
  initialValues?: Record<string, string>;
  onBack: () => void;
  onBegin: (payload: { starter: RecipeStarter; params: Record<string, unknown>; message: string; title: string }) => void;
  onPreview?: () => void;
  onDuplicate?: () => void;
  onDelete?: () => void;
  onOpenFolder?: () => void;
  onRename?: (name: string) => void;
  onEdit?: () => void;
}) {
  const starters = recipeStarters(recipe);
  const stages = recipeStages(recipe);
  const [starterId, setStarterId] = useState<string>(initialStarterId ?? starters[0]?.id ?? "begin");
  const starter = starters.find((s) => s.id === starterId) ?? starters[0];
  const [values, setValues] = useState<Record<string, string>>(initialValues ?? {});
  const [editingName, setEditingName] = useState(false);
  const formRef = useRef<HTMLDivElement>(null);
  const Icon = recipeIcon(recipe.icon);
  const yours = recipe.source === "user";
  const runnable = recipeCanRun(recipe);

  useEffect(() => {
    if (!initialStarterId) return;
    formRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [initialStarterId]);

  const privacy = useMemo(() => {
    const bits = [];
    if (recipe.privacy.excludeSleep) bits.push("Sleep");
    if (recipe.privacy.excludeGlobalMemory) bits.push("global memory");
    if (!bits.length) return "This run keeps the recipe's privacy settings.";
    return `This run leaves ${bits.join(" and ")} out.`;
  }, [recipe.privacy.excludeGlobalMemory, recipe.privacy.excludeSleep]);

  const begin = () => {
    if (!starter) return;
    onBegin({
      starter,
      params: starterParams(starter, values),
      message: composeStarterMessage(starter, values),
      title: runTitleFromStarter(recipe, starter, values),
    });
  };

  return (
    <Page
      title={recipe.name}
      subtitle={recipeSummary(recipe)}
      actions={
        <Box sx={{ display: "flex", gap: 0.5, flexWrap: "wrap", justifyContent: "flex-end" }}>
          {onDuplicate && (
            <Button onClick={onDuplicate} sx={{ textTransform: "none" }}>
              Duplicate
            </Button>
          )}
          {yours && onEdit && (
            <Button onClick={onEdit} sx={{ textTransform: "none" }}>
              Edit
            </Button>
          )}
          {yours && onOpenFolder && (
            <Button onClick={onOpenFolder} sx={{ textTransform: "none" }}>
              Open folder
            </Button>
          )}
          {yours && onDelete && (
            <Button onClick={onDelete} sx={{ textTransform: "none", color: "var(--oh-red)" }}>
              Delete
            </Button>
          )}
          <Button onClick={onBack} sx={{ textTransform: "none" }}>
            Recipes
          </Button>
        </Box>
      }
    >
      {yours && onRename && (
        <Box sx={{ mb: 1.5 }}>
          {editingName ? (
            <InputBase
              autoFocus
              defaultValue={recipe.name}
              aria-label="Recipe name"
              onBlur={(e) => {
                setEditingName(false);
                const next = e.target.value.trim();
                if (next && next !== recipe.name) onRename(next);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") (e.target as HTMLInputElement).blur();
                if (e.key === "Escape") setEditingName(false);
              }}
              sx={{ fontSize: 15, width: "100%", maxWidth: 360 }}
            />
          ) : (
            <Button onClick={() => setEditingName(true)} sx={{ textTransform: "none", px: 0, color: "var(--oh-label-2)" }}>
              Rename
            </Button>
          )}
        </Box>
      )}
      {recipe.problem && (
        <Typography sx={{ color: "var(--oh-red)", mb: 2, lineHeight: 1.45 }}>{recipe.problem}</Typography>
      )}
      <Box sx={{ display: "flex", alignItems: "center", gap: 1.25, mb: 2 }}>
        <Box
          aria-hidden
          sx={{
            width: 44,
            height: 44,
            borderRadius: "12px",
            bgcolor: "var(--oh-accent-soft)",
            color: "var(--oh-accent)",
            display: "grid",
            placeItems: "center",
          }}
        >
          <Icon />
        </Box>
        <Box>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-3)" }}>{recipeOrigin(recipe)}</Typography>
          <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>{recipeDuration(recipe)}</Typography>
          <Typography sx={{ fontSize: 16, mt: 0.25 }}>{recipeOutcome(recipe)}</Typography>
        </Box>
      </Box>

      <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 1.25 }}>
        What you will do
      </Typography>
      <Box component="ol" aria-label="Stages" sx={{ m: 0, p: 0, listStyle: "none", mb: 2.5 }}>
        {stages.map((stage, i) => (
          <Box component="li" key={stage.id} sx={{ display: "flex", gap: 1.5, mb: 1.1 }}>
            <Box
              aria-hidden
              sx={{
                width: 10,
                display: "flex",
                flexDirection: "column",
                alignItems: "center",
                pt: 0.7,
              }}
            >
              <Box sx={{ width: 9, height: 9, borderRadius: "50%", bgcolor: "var(--oh-accent)" }} />
              {i < stages.length - 1 && <Box sx={{ width: 1.5, flex: 1, bgcolor: "var(--oh-separator)", mt: 0.6 }} />}
            </Box>
            <Box sx={{ pb: 0.5 }}>
              <Typography sx={{ fontSize: 16, fontWeight: 650 }}>{stage.label}</Typography>
              <Typography sx={{ fontSize: 14.5, color: "var(--oh-label-2)", lineHeight: 1.45 }}>{stage.summary}</Typography>
            </Box>
          </Box>
        ))}
      </Box>

      <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1, mb: 2.5, color: "var(--oh-label-2)" }}>
        <LockIcon sx={{ fontSize: 18, mt: 0.2 }} aria-hidden />
        <Typography sx={{ fontSize: 14.5, lineHeight: 1.45 }}>
          {privacy} {recipe.privacy.localOnly ? "This run stays on this Mac." : "This run keeps the recipe's privacy settings."}
        </Typography>
      </Box>

      <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 1.25 }}>
        How do you want to begin?
      </Typography>
      <Box sx={{ display: "grid", gridTemplateColumns: { xs: "1fr", md: "1fr 1fr 1fr" }, gap: 1.25, mb: 2 }}>
        {starters.map((item) => {
          const selected = item.id === starter?.id;
          return (
            <Box
              key={item.id}
              component="button"
              type="button"
              aria-pressed={selected}
              onClick={() => {
                setStarterId(item.id);
                setValues({});
                requestAnimationFrame(() => formRef.current?.scrollIntoView?.({ block: "nearest" }));
              }}
              sx={{
                ...CARD_SX,
                textAlign: "left",
                cursor: "pointer",
                border: 0,
                outline: selected ? "2px solid var(--oh-accent)" : "none",
                "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
              }}
            >
              <Typography sx={{ fontSize: 16, fontWeight: 650 }}>{item.label}</Typography>
              <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", mt: 0.5, lineHeight: 1.45 }}>{item.promise}</Typography>
            </Box>
          );
        })}
      </Box>

      {starter && starter.fields.length > 0 && (
        <Box ref={formRef} sx={{ ...CARD_SX, mb: 2.5, scrollMarginBottom: 72 }} aria-label={`${starter.label} details`}>
          {starter.fields.map((field) => (
            <Box key={field.key} sx={{ mb: 1.75 }}>
              <Typography component="label" htmlFor={`starter-${field.key}`} sx={{ display: "block", fontSize: 13.5, fontWeight: 600, mb: 0.6 }}>
                {field.label}
              </Typography>
              {field.type === "chips" ? (
                <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.75 }}>
                  {field.options.map((option) => {
                    const on = values[field.key] === option;
                    return (
                      <Button
                        key={option}
                        aria-pressed={on}
                        onClick={() => setValues((v) => ({ ...v, [field.key]: option }))}
                        sx={{
                          textTransform: "none",
                          borderRadius: "999px",
                          bgcolor: on ? "var(--oh-accent)" : "var(--oh-fill-2)",
                          color: on ? "var(--oh-on-accent)" : "var(--oh-label)",
                          "&:hover": { bgcolor: on ? "var(--oh-accent)" : "var(--oh-fill-2)" },
                        }}
                      >
                        {option}
                      </Button>
                    );
                  })}
                </Box>
              ) : (
                <InputBase
                  id={`starter-${field.key}`}
                  value={values[field.key] ?? ""}
                  placeholder={field.placeholder ?? ""}
                  multiline={field.type === "textarea"}
                  minRows={field.type === "textarea" ? 3 : 1}
                  onChange={(e) => setValues((v) => ({ ...v, [field.key]: e.target.value }))}
                  sx={{
                    width: "100%",
                    px: 1.25,
                    py: 0.85,
                    borderRadius: "10px",
                    bgcolor: "var(--oh-fill)",
                    fontSize: 15,
                  }}
                />
              )}
            </Box>
          ))}
        </Box>
      )}

      <Box
        sx={{
          position: "sticky",
          bottom: 0,
          display: "flex",
          gap: 1.25,
          alignItems: "center",
          pt: 1.5,
          pb: 0.5,
          bgcolor: "var(--oh-content)",
        }}
      >
        <Button variant="contained" onClick={begin} disabled={!runnable} sx={{ textTransform: "none", borderRadius: "10px", px: 2.5 }}>
          Begin
        </Button>
        {onPreview && runnable && (
          <Button onClick={onPreview} sx={{ textTransform: "none" }}>
            See a sample
          </Button>
        )}
      </Box>
    </Page>
  );
}
