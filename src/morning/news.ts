export interface NewsTopic { projectId: string; query: string }
export interface NewsSettings { enabled: boolean; topics: NewsTopic[]; period: 'day' | 'week' | 'month'; count: number }
export interface NewsArticle { title: string; url: string; snippet: string; publisher: string; published: string | null; topic: string; projectId: string }
export interface NewsFeed { articles: NewsArticle[]; fetchedAt: string | null; warnings: string[] }
export const NEWS_DEFAULTS: NewsSettings = { enabled: false, topics: [], period: 'week', count: 6 };
