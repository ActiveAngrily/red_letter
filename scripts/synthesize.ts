import { SynthesisEngine } from '../src/lib/ai/SynthesisEngine';
import { createAdminClient } from '../src/lib/server/appwrite';
import { Query, ID } from 'node-appwrite';

async function runSynthesisPipeline() {
    console.log('Starting Red Letter Synthesis Pipeline...');
    
    if (!process.env.APPWRITE_DATABASE_ID || !process.env.APPWRITE_ARTICLES_COLLECTION_ID || !process.env.APPWRITE_RAW_CLUSTERS_COLLECTION_ID) {
        throw new Error("Missing Appwrite Env Vars");
    }

    const { databases } = await createAdminClient();
    const dbId = process.env.APPWRITE_DATABASE_ID;
    const rawClustersId = process.env.APPWRITE_RAW_CLUSTERS_COLLECTION_ID;
    const articlesId = process.env.APPWRITE_ARTICLES_COLLECTION_ID;

    try {
        // 1. Fetch pending raw clusters
        const pendingResponse = await databases.listDocuments(
            dbId,
            rawClustersId,
            [
                Query.equal('status', 'pending'),
                Query.limit(50)
            ]
        );

        const pendingClusters = pendingResponse.documents;
        if (pendingClusters.length === 0) {
            console.log('No pending clusters to synthesize. Exiting.');
            return;
        }

        console.log(`Found ${pendingClusters.length} pending clusters. Booting Synthesis Engine...`);
        const synthesisEngine = new SynthesisEngine();
        
        let synthesizedCount = 0;
        let requestCount = 0;
        const sleep = (ms: number) => new Promise(r => setTimeout(r, ms));

        for (const doc of pendingClusters) {
            try {
                // Parse the JSON array of articles
                const articles = JSON.parse(doc.articlesJson);
                
                const cluster = {
                    id: doc.clusterId,
                    themeHeadline: doc.themeHeadline,
                    articles
                };

                // Rate limiting protection
                if (requestCount > 0 && requestCount % 14 === 0) {
                    console.log(`[Synthesis] Reached 14 requests. Waiting 60s for API replenishment...`);
                    await sleep(60000);
                }
                requestCount++;

                const article = await synthesisEngine.synthesize(cluster);
                
                if (article) {
                    console.log(`[Synthesis] Saving "${article.title}" to Appwrite Articles collection...`);
                    await databases.createDocument(
                        dbId,
                        articlesId,
                        ID.unique(),
                        {
                            title: article.title,
                            summary: article.summary,
                            markdownContent: article.content,
                            imageUrl: article.imageUrl || null,
                            category: 'News',
                            author: "Red Letter AI",
                            sources: article.sources
                        }
                    );
                    
                    // Mark as processed
                    await databases.updateDocument(dbId, rawClustersId, doc.$id, {
                        status: 'processed'
                    });
                    
                    synthesizedCount++;
                    console.log(` -> Successfully saved and marked as processed.`);
                }
            } catch (err) {
                console.error(`Failed to process cluster ${doc.$id}:`, err);
            }
        }
        
        console.log(`\nSynthesis Pipeline Completed Successfully! Published ${synthesizedCount} articles.`);

    } catch (error) {
        console.error('Synthesis Pipeline Failed:', error);
    }
}

runSynthesisPipeline();
