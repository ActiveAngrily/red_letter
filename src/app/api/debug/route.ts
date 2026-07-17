import { NextResponse } from 'next/server';
import { getLatestArticles, getLatestEdition } from '@/lib/server/queries';

export const dynamic = 'force-dynamic';

export async function GET() {
    try {
        const isStaging = process.env.VERCEL_GIT_COMMIT_REF === 'staging' || process.env.VERCEL_ENV === 'preview';
        
        let articlesError = null;
        let articles: any[] = [];
        try {
            articles = await getLatestArticles(100);
        } catch (e: any) {
            articlesError = e.message;
        }

        let editionError = null;
        let edition = null;
        try {
            edition = await getLatestEdition();
        } catch (e: any) {
            editionError = e.message;
        }

        return NextResponse.json({
            environment: {
                VERCEL_GIT_COMMIT_REF: process.env.VERCEL_GIT_COMMIT_REF,
                VERCEL_ENV: process.env.VERCEL_ENV,
                isStaging,
                articlesCollectionId: isStaging ? 'articles_staging' : (process.env.NEXT_PUBLIC_APPWRITE_COLLECTION_ID || 'articles'),
                editionsCollectionId: isStaging ? 'editions_staging' : (process.env.NEXT_PUBLIC_APPWRITE_EDITIONS_COLLECTION_ID || 'editions'),
                NEXT_PUBLIC_APPWRITE_DATABASE_ID: process.env.NEXT_PUBLIC_APPWRITE_DATABASE_ID,
                NEXT_PUBLIC_APPWRITE_ENDPOINT: process.env.NEXT_PUBLIC_APPWRITE_ENDPOINT,
                NEXT_PUBLIC_APPWRITE_PROJECT: process.env.NEXT_PUBLIC_APPWRITE_PROJECT
            },
            articlesError,
            articlesCount: articles.length,
            articlesPreview: articles.slice(0, 2),
            editionError,
            editionFound: !!edition,
            editionPreview: edition
        });
    } catch (e: any) {
        return NextResponse.json({ fatalError: e.message }, { status: 500 });
    }
}
