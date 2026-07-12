import { createAdminClient } from './appwrite';
import { Query } from 'node-appwrite';

const dbId = process.env.NEXT_PUBLIC_APPWRITE_DATABASE_ID!;
const articlesCollectionId = process.env.NEXT_PUBLIC_APPWRITE_ARTICLES_COLLECTION_ID!;
const editionsCollectionId = process.env.NEXT_PUBLIC_APPWRITE_EDITIONS_COLLECTION_ID!;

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

export async function getLatestArticles(limit: number = 10, categorySlug?: string): Promise<ArticleDocument[]> {
    try {
        const { databases } = await createAdminClient();
        // Since we can't be sure of DB indexes without console access, we fetch a larger batch
        // and filter in-memory. In production with proper indexes, you'd use Query.equal('category', mappedCategory)
        const response = await databases.listDocuments(
            dbId,
            articlesCollectionId,
            [
                Query.orderDesc('$createdAt'),
                Query.limit(categorySlug ? 100 : limit) 
            ]
        );
        
        let docs = response.documents as unknown as ArticleDocument[];
        
        if (categorySlug) {
            // Map the slug from the URL to the exact category strings produced by AI writers
            const categoryMap: Record<string, string> = {
                'india': 'India',
                'world': 'Politics & World',
                'politics': 'Politics & World',
                'business': 'Business & Economy',
                'tech': 'Technology & Science',
                'science': 'Technology & Science',
                'health': 'Technology & Science', // Fallback or separate
                'sports': 'Sports & Breaking',
                'culture': 'Arts & Culture'
            };
            
            const targetCategory = categoryMap[categorySlug.toLowerCase()];
            if (targetCategory) {
                docs = docs.filter(doc => doc.category === targetCategory);
            }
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
