const fs = require('fs');
const path = process.env.NRO_MONGODB_BACKUP_PATH;
if (!path) throw new Error('NRO_MONGODB_BACKUP_PATH is required');
const session = db.getMongo().startSession();
let collections;
try {
  const names = db.getCollectionNames().filter(name => !name.startsWith('system.')).sort();
  session.startTransaction({readConcern:{level:'snapshot'},writeConcern:{w:'majority',j:true}});
  const snapshot = session.getDatabase(db.getName());
  collections = names.map(name => ({name,documents:snapshot.getCollection(name).find().toArray()}));
  session.commitTransaction();
} catch (error) {
  try { session.abortTransaction(); } catch (_) {}
  throw error;
} finally { session.endSession(); }
fs.writeFileSync(path, EJSON.stringify(collections, null, 2, {relaxed:false}), {encoding:'utf8',flag:'wx'});
print('MongoDB snapshot: ' + collections.length + ' collections; ' + path);
