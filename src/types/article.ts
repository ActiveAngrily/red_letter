export type DisplayMode = 'HERO' | 'FEATURE' | 'LIST_ITEM' | 'HEADLINE_ONLY' | 'OP_ED' | 'COMPACT_LIST_ITEM';

export interface Article {
  id: string;
  title: string;
  summary?: string;
  category: string;
  author: string;
  timePublished: string;
  imageUrl?: string;
  displayMode: DisplayMode;
}

export type BlockType = 
  | 'HERO_PACKAGE'
  | 'BRIEFING_STACK'
  | 'DOUBLE_BRIEFING_STACK'
  | 'FEATURE_GRID'
  | 'DOUBLE_FEATURE_GRID'
  | 'OPINION_COLUMN'
  | 'COMPACT_STACK';

export interface LayoutBlock {
  id: string;
  type: BlockType;
  sectionTitle?: string;
  articles: Article[];
  colSpan?: number;
  rowSpan?: number;
}

export interface FrontpageEdition {
  editionNumber: number;
  publishedAt: string;
  blocks: LayoutBlock[];
}
