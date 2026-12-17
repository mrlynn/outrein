export interface SynthesisIdea {
  id: string; nightId: string; status: 'pending' | 'kept' | 'dismissed'; createdAt: string;
  tasks?: { id: string; projectId: string; title: string; state: string }[];
  title: string; explanation: string; action: string; caveat: string; model: string; stale: boolean;
  evidence: { id: string; projectId: string; projectName?: string; text: string; currentStatus: string; page?: string | null; chats: { id: string; title: string }[]; sources: string[] }[];
}
export const SAMPLE_IDEAS: SynthesisIdea[] = [{
  id: 'sample-clock', nightId: 'n1', status: 'pending', createdAt: '2026-12-14T02:18:00Z', model: 'Preview example', stale: false,
  title: 'Could a shared clock-testing pattern help both projects?',
  explanation: 'The game advances on a fixed time step, while the garden planner advances seasons on a daily tick. Both could benefit from tests that advance time explicitly.',
  action: 'Try a small fake-clock test in each project, then compare the test helpers before sharing any code.',
  caveat: 'The time scales differ. A common testing pattern may help even if the implementations should stay separate.',
  evidence: [
    { id: 'sample-game', projectId: 'pp1', projectName: 'Breakout Game', text: 'The game loop runs on a fixed 120 Hz step.', currentStatus: 'active', chats: [{ id: 'pc1', title: 'Breakout levels refactor' }], sources: [] },
    { id: 'sample-garden', projectId: 'pp2', projectName: 'Garden planner', text: 'The planner runs its seasons on a fixed daily tick.', currentStatus: 'active', chats: [], sources: [] },
  ],
}];
