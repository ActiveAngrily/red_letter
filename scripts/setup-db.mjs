import { Client, Databases } from 'node-appwrite';

async function setupDatabase() {
  const client = new Client()
    .setEndpoint(process.env.NEXT_PUBLIC_APPWRITE_ENDPOINT)
    .setProject(process.env.NEXT_PUBLIC_APPWRITE_PROJECT)
    .setKey(process.env.APPWRITE_API_KEY);

  const databases = new Databases(client);
  const dbId = process.env.NEXT_PUBLIC_APPWRITE_DATABASE_ID || 'news_aggregator_db';

  try {
    console.log(`Checking for database ${dbId}...`);
    try {
      await databases.get(dbId);
      console.log('Database already exists.');
    } catch (e) {
      if (e.code === 404) {
        console.log('Database not found. Creating...');
        await databases.create(dbId, 'News Aggregator Database');
        console.log('Database created.');
      } else {
        throw e;
      }
    }

    // Create Articles Collection
    const articlesCollectionId = 'articles';
    try {
      await databases.createCollection(dbId, articlesCollectionId, 'Articles');
      console.log('Created Articles collection.');
      
      // Attributes for Articles
      await databases.createStringAttribute(dbId, articlesCollectionId, 'title', 255, true);
      await databases.createStringAttribute(dbId, articlesCollectionId, 'summary', 5000, true);
      await databases.createStringAttribute(dbId, articlesCollectionId, 'markdownContent', 1000000, true);
      await databases.createStringAttribute(dbId, articlesCollectionId, 'category', 255, true);
      await databases.createStringAttribute(dbId, articlesCollectionId, 'author', 255, true);
      await databases.createStringAttribute(dbId, articlesCollectionId, 'imageUrl', 1000, false);
      await databases.createStringAttribute(dbId, articlesCollectionId, 'sources', 1000, false, null, true); // array
      console.log('Created Articles attributes.');
    } catch (e) {
      if (e.code === 409) {
        console.log('Articles collection already exists.');
      } else {
        console.error('Error creating Articles collection:', e);
      }
    }

    // Create Editions Collection
    const editionsCollectionId = 'editions';
    try {
      await databases.createCollection(dbId, editionsCollectionId, 'Editions');
      console.log('Created Editions collection.');
      
      // Attributes for Editions
      await databases.createIntegerAttribute(dbId, editionsCollectionId, 'editionNumber', true);
      await databases.createStringAttribute(dbId, editionsCollectionId, 'publishedAt', 255, true);
      await databases.createStringAttribute(dbId, editionsCollectionId, 'layoutData', 1000000, true); // JSON string
      await databases.createBooleanAttribute(dbId, editionsCollectionId, 'isActive', true);
      console.log('Created Editions attributes.');
    } catch (e) {
      if (e.code === 409) {
        console.log('Editions collection already exists.');
      } else {
        console.error('Error creating Editions collection:', e);
      }
    }

    // Create SavedArticles Collection
    const savedArticlesCollectionId = 'saved_articles';
    try {
      await databases.createCollection(dbId, savedArticlesCollectionId, 'Saved Articles');
      console.log('Created SavedArticles collection.');
      
      // Attributes for SavedArticles
      await databases.createStringAttribute(dbId, savedArticlesCollectionId, 'userId', 255, true);
      await databases.createStringAttribute(dbId, savedArticlesCollectionId, 'articleId', 255, true);
      await databases.createDatetimeAttribute(dbId, savedArticlesCollectionId, 'savedAt', true);
      console.log('Created SavedArticles attributes.');
    } catch (e) {
      if (e.code === 409) {
        console.log('SavedArticles collection already exists.');
      } else {
        console.error('Error creating SavedArticles collection:', e);
      }
    }

    console.log('Phase 1 Schema Setup Complete!');

  } catch (error) {
    console.error('Error setting up database:', error);
  }
}

setupDatabase();
