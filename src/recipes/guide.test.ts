import { describe, expect, it } from "vitest";
import { composeStarterMessage, isApprovePhrase, nowState, recipeStarters, stageLabelFromId, stageWasSkipped } from "./guide";
import { SAMPLE_APPROVAL_VIEW, SAMPLE_INTENT_VIEW, SAMPLE_LEARN_VIEW, SAMPLE_RECIPES } from "./fixture";

describe("recipe guide", () => {
  it("fills default starters when a recipe has none", () => {
    const bare = { ...SAMPLE_RECIPES[0], starters: [] };
    expect(recipeStarters(bare)[0].id).toBe("begin");
  });

  it("treats a typed approve as a pointer to the cards", () => {
    expect(isApprovePhrase("approve")).toBe(true);
    expect(isApprovePhrase("Approve all")).toBe(true);
    expect(isApprovePhrase("please approve the second stanza")).toBe(false);
  });

  it("builds the Now card for intent and waiting approval", () => {
    expect(nowState(SAMPLE_INTENT_VIEW).kind).toBe("now");
    expect(nowState(SAMPLE_APPROVAL_VIEW).kind).toBe("approval");
    expect(nowState(SAMPLE_APPROVAL_VIEW).approveAll).toBe(true);
  });

  it("turns a stage id into a plain label", () => {
    expect(stageLabelFromId("stanza_map")).toBe("Stanza Map");
    expect(stageLabelFromId("arc_shaping")).toBe("Arc Shaping");
  });

  it("treats a skipped stage as skipped, not done", () => {
    expect(stageWasSkipped(SAMPLE_LEARN_VIEW, "aim")).toBe(true);
    expect(stageWasSkipped(SAMPLE_LEARN_VIEW, "map")).toBe(true);
    expect(stageWasSkipped(SAMPLE_LEARN_VIEW, "practice")).toBe(false);
    expect(nowState(SAMPLE_LEARN_VIEW, "aim").sentence).toBe("This stage was skipped.");
    expect(nowState(SAMPLE_LEARN_VIEW).sentence).toBe("Answer in your own words. A rough try is more useful than a perfect one.");
  });

  it("composes a starter message from filled fields", () => {
    const starter = SAMPLE_RECIPES[0].starters[0];
    const message = composeStarterMessage(starter, { recipient: "a friend", tone: "Quiet" });
    expect(message).toContain("Who is it for?: a friend");
    expect(message).toContain("Tone: Quiet");
  });
});
