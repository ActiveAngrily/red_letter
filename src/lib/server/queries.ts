import { createAdminClient } from './appwrite';
import { Query } from 'node-appwrite';

const dbId = process.env.NEXT_PUBLIC_APPWRITE_DATABASE_ID || 'news_aggregator_db';
const isStaging = process.env.NEXT_PUBLIC_VERCEL_GIT_COMMIT_REF === 'staging' || process.env.VERCEL_ENV === 'preview';
const articlesCollectionId = isStaging ? 'articles_staging' : (process.env.NEXT_PUBLIC_APPWRITE_ARTICLES_COLLECTION_ID || 'articles');
const editionsCollectionId = isStaging ? 'editions_staging' : (process.env.NEXT_PUBLIC_APPWRITE_EDITIONS_COLLECTION_ID || 'editions');

export interface ArticleDocument {
    $id: string;
    $createdAt: string;
    title: string;
    summary: string;
    markdownContent: string;
    imageUrl?: string;
    category: string;
    author: string;
    sources: string[];
}

export function normalizeCategory(category: string | undefined | null): string {
    if (!category) return 'News';
    const cat = category.toLowerCase();
    if (cat.includes('sports') || cat.includes('breaking')) return 'Sports';
    if (cat.includes('tech') || cat.includes('science')) return 'Tech';
    if (cat.includes('business') || cat.includes('economy')) return 'Business';
    if (cat === 'politics & world' || cat === 'politics') return 'Politics';
    if (cat.includes('world')) return 'World';
    if (cat.includes('culture') || cat.includes('arts')) return 'Culture';
    if (cat.includes('india')) return 'India';
    return category; // fallback
}

export async function getLatestArticles(limit: number = 10, categorySlug?: string): Promise<ArticleDocument[]> {
    try {
        const { databases } = await createAdminClient();
        // Since we can't be sure of DB indexes without console access, we fetch a larger batch
        // and filter in-memory.
        const response = await databases.listDocuments(
            dbId,
            articlesCollectionId,
            [
                Query.orderDesc('$createdAt'),
                Query.limit(categorySlug ? 100 : limit) 
            ]
        );
        
        let docs = response.documents as unknown as ArticleDocument[];
        
        // Normalize categories for all returned docs to match frontend single-word expectation
        docs = docs.map(doc => ({
            ...doc,
            category: normalizeCategory(doc.category)
        }));
        
        if (categorySlug) {
            const targetCategory = normalizeCategory(categorySlug).toLowerCase();
            docs = docs.filter(doc => doc.category.toLowerCase() === targetCategory);
            docs = docs.slice(0, limit);
        }
        
        return docs;
    } catch (error) {
        console.error('Failed to fetch latest articles:', error);
        return [];
    }
}

export async function getArticleById(id: string): Promise<ArticleDocument | null> {
    try {
        const { databases } = await createAdminClient();
        const document = await databases.getDocument(
            dbId,
            articlesCollectionId,
            id
        );
        const doc = document as unknown as ArticleDocument;
        return {
            ...doc,
            category: normalizeCategory(doc.category)
        };
    } catch (error) {
        console.error(`Failed to fetch article ${id}:`, error);
        return null;
    }
}

export async function saveSynthesizedArticle(article: { title: string, summary: string, content: string, sources: string[], imageUrl?: string, publishedAt: string, authorAlias?: string, category?: string }): Promise<ArticleDocument | null> {
    try {
        const { databases } = await createAdminClient();
        const document = await databases.createDocument(
            dbId,
            articlesCollectionId,
            'unique()', // Node-Appwrite equivalent of ID.unique() is usually string 'unique()'
            {
                title: article.title,
                summary: article.summary,
                markdownContent: article.content,
                sources: article.sources,
                imageUrl: article.imageUrl || null,
                category: article.category || 'News',
                author: article.authorAlias || 'Red Letter AI'
            }
        );
        return document as unknown as ArticleDocument;
    } catch (error) {
        console.error('Failed to save synthesized article:', error);
        return null;
    }
}

export interface EditionDocument {
    $id: string;
    $createdAt: string;
    publishedAt: string;
    layoutData: string;
    editionNumber: number;
    isActive: boolean;
}

export async function getLatestEdition(): Promise<EditionDocument | null> {
    try {
        const { databases } = await createAdminClient();
        const response = await databases.listDocuments(
            dbId,
            editionsCollectionId,
            [
                Query.equal('isActive', true),
                Query.orderDesc('$createdAt'),
                Query.limit(1)
            ]
        );
        
        if (response.documents.length > 0) {
            return response.documents[0] as unknown as EditionDocument;
        }
        return null;
    } catch (error) {
        console.error('Failed to fetch latest edition:', error);
        return null;
    }
}
