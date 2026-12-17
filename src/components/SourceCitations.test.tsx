import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { MessageBubble, parseSourceLink } from './MessageBubble';
afterEach(cleanup);

it('opens saved and streaming citations at the exact source message', () => {
  const open = vi.fn();
  for (const streaming of [false, true]) {
    const view = render(<MessageBubble role="assistant" streaming={streaming} onOpenChat={open}
      content="A hypothesis [Plan for Dream Analysis](#outrein/chat/chat-1/message/msg-2). Uncertainty: reuse needs validation." />);
    fireEvent.click(screen.getByRole('link', { name: 'Plan for Dream Analysis' }));
    expect(open).toHaveBeenLastCalledWith('chat-1', 'msg-2');
    expect(screen.getByText(/Uncertainty: reuse needs validation/)).toBeTruthy();
    view.unmount();
  }
});

it('supports chat fallbacks and does not interpret external or malformed URLs as sources', () => {
  expect(parseSourceLink('#outrein/chat/chat-1')).toEqual({ chatId: 'chat-1', messageId: undefined });
  expect(parseSourceLink('https://example.com/#outrein/chat/chat-1')).toBeNull();
  expect(parseSourceLink('#outrein/chat/../message/m')).toBeNull();
  render(<MessageBubble role="assistant" onOpenChat={vi.fn()}
    content="[Web](https://example.com) [Bad](#outrein/chat/../message/m) [Unsafe](javascript:alert%281%29)" />);
  expect(screen.getByRole('link', { name: 'Web' }).getAttribute('href')).toBe('https://example.com');
  expect(screen.queryByRole('link', { name: 'Bad' })).toBeNull();
  expect(screen.getByText('Unsafe').getAttribute('href')).not.toContain('javascript:');
});
