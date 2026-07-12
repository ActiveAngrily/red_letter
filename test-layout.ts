import { Client, Databases } from 'node-appwrite';
const client = new Client().setEndpoint('https://cloud.appwrite.io/v1').setProject('red_letter').setKey('372dc26baef6856525145749f7ba3fcb008d5ed4c8b6710b1062f4b2326168dc0be2413a69ccff3d79a78129cc8da0fbeee7f078be1a65fc34bc14a1a5b8106ed464016b801aeb4ff8c21820b001d2932b724b455dc87ff81a4bdfce3685f085731ff2d3d0f01dc07f9c9dfbd33fba11b19be55d04cc636ef73dc3398f6236b2');
const db = new Databases(client);
async function run() {
  const docs = await db.listDocuments('news_aggregator_db', 'editions');
  const latest = docs.documents[0];
  console.log(JSON.stringify(JSON.parse(latest.layoutData), null, 2));
}
run();
