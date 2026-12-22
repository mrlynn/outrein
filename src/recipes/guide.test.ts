import { describe, expect, it } from "vitest";
import { composeStarterMessage, isApprovePhrase, nowState, recipeStarters, stageLabelFromId } from "./guide";
import { SAMPLE_APPROVAL_VIEW, SAMPLE_INTENT_VIEW, SAMPLE_RECIPES } from "./fixture";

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

  it("composes a starter message from filled fields", () => {
    const starter = SAMPLE_RECIPES[0].starters[0];
    const message = composeStarterMessage(starter, { recipient: "a friend", tone: "Quiet" });
    expect(message).toContain("Who is it for?: a friend");
    expect(message).toContain("Tone: Quiet");
  });
});
