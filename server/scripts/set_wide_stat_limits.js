const fs = require('fs');
const databaseName = process.env.NRO_MONGODB_DATABASE;
const backupPath = process.env.NRO_WIDE_STATS_BACKUP_PATH;
if (!databaseName || !/^[a-zA-Z0-9_-]+$/.test(databaseName) || !backupPath) {
  throw new Error('Explicit database name and backup path are required');
}
if (process.env.NRO_APPLY_WIDE_STATS !== '1') {
  throw new Error('Run enable_wide_stat_limits.ps1 to apply this migration');
}
const target = db.getSiblingDB(databaseName);
const before = target.getCollection('power_limit').find().sort({_id: 1}).toArray();
if (!before.length || !target.getCollection('players').countDocuments({})) {
  throw new Error('Configured game database is incomplete');
}
fs.writeFileSync(backupPath, EJSON.stringify({database: databaseName, collection: 'power_limit', documents: before}, null, 2, {relaxed: false}), {flag: 'wx'});
const session = db.getMongo().startSession();
try {
  session.startTransaction({readConcern: {level: 'snapshot'}, writeConcern: {w: 'majority', j: true}});
  const writer = session.getDatabase(databaseName);
  const revision = writer.getCollection('_nro_repository').updateOne({_id: 'state'}, {$inc: {revision: Long.fromString('1')}});
  if (revision.matchedCount !== 1) throw new Error('Native repository metadata is missing');
  const maximum = Long.fromString('2000000000000');
  const update = writer.getCollection('power_limit').updateMany({}, {$set: {hp: maximum, mp: maximum, damage: maximum}});
  if (update.matchedCount !== before.length) throw new Error('Power-limit rows changed concurrently');
  const after = writer.getCollection('power_limit').find().sort({_id: 1}).toArray();
  for (let index = 0; index < after.length; index++) {
    for (const field of ['hp', 'mp', 'damage']) {
      if (after[index][field].toString() !== '2000000000000') throw new Error('Unexpected stat limit');
      delete before[index][field];
      delete after[index][field];
    }
    if (EJSON.stringify(before[index], null, 0, {relaxed: false}) !== EJSON.stringify(after[index], null, 0, {relaxed: false})) {
      throw new Error('An unrelated power-limit field changed');
    }
  }
  session.commitTransaction();
  print(JSON.stringify({success: true, database: databaseName, levels: update.matchedCount, maximum: '2000000000000', backup: backupPath}));
} catch (error) {
  try { session.abortTransaction(); } catch (_) {}
  throw error;
} finally {
  session.endSession();
}
