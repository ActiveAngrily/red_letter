export const appwriteConfig = {
  endpoint: process.env.NEXT_PUBLIC_APPWRITE_ENDPOINT || '',
  projectId: process.env.NEXT_PUBLIC_APPWRITE_PROJECT || '',
  databaseId: process.env.NEXT_PUBLIC_APPWRITE_DATABASE_ID || 'news_aggregator_db',
  
  // Staging logic based on Vercel preview environments
  articlesCollectionId: (process.env.NEXT_PUBLIC_VERCEL_GIT_COMMIT_REF === 'staging' || process.env.VERCEL_ENV === 'preview')
    ? 'articles_staging' 
    : (process.env.NEXT_PUBLIC_APPWRITE_ARTICLES_COLLECTION_ID || 'articles'),
    
  editionsCollectionId: (process.env.NEXT_PUBLIC_VERCEL_GIT_COMMIT_REF === 'staging' || process.env.VERCEL_ENV === 'preview')
    ? 'editions_staging' 
    : (process.env.NEXT_PUBLIC_APPWRITE_EDITIONS_COLLECTION_ID || 'editions'),
    
  apiKey: process.env.APPWRITE_API_KEY || ''
};
