import { createAdminClient } from './appwrite';
import { Query } from 'node-appwrite';

const dbId = process.env.NEXT_PUBLIC_APPWRITE_DATABASE_ID!;
const articlesCollectionId = process.env.NEXT_PUBLIC_APPWRITE_ARTICLES_COLLECTION_ID!;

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

export async function getLatestArticles(limit: number = 10): Promise<ArticleDocument[]> {
    try {
        const { databases } = await createAdminClient();
        const response = await databases.listDocuments(
            dbId,
            articlesCollectionId,
            [
                Query.orderDesc('$createdAt'),
                Query.limit(limit)
            ]
        );
        
        return response.documents as unknown as ArticleDocument[];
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
        return document as unknown as ArticleDocument;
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
