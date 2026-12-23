const fs = require('fs');
const path = process.env.NRO_MONGODB_RESTORE_PATH;
const force = process.env.NRO_MONGODB_RESTORE_FORCE === '1';
const gameDataOnly = process.env.NRO_MONGODB_RESTORE_GAME_DATA === '1';
const requireEmpty = process.env.NRO_MONGODB_RESTORE_REQUIRE_EMPTY === '1';
if (!path) throw new Error('NRO_MONGODB_RESTORE_PATH is required');
if (force && gameDataOnly) throw new Error('Game data updates cannot be combined with a full overwrite.');

const raw = fs.readFileSync(path, { encoding: 'utf8' }).replace(/^\uFEFF/, '');
const collections = EJSON.parse(raw, { relaxed: false });
if (!Array.isArray(collections)) {
  throw new Error('Snapshot EJSON must be an array of { name, documents } objects');
}
const names = new Set();
for (const entry of collections) {
  if (!entry || typeof entry.name !== 'string' || !entry.name || !Array.isArray(entry.documents)) {
    throw new Error('Invalid collection entry in snapshot');
  }
  if (names.has(entry.name)) throw new Error('Repeated collection in snapshot: ' + entry.name);
  names.add(entry.name);
}

if (gameDataOnly) {
  updateGameData(collections);
  quit(0);
}
const existing = db.getCollectionNames().filter(name => !name.startsWith('system.'));
if (existing.length > 0 && !force) {
  if (requireEmpty) throw new Error('Database already has data. Choose the game data update option.');
  print('[Restore] Database already has ' + existing.length + ' collections; skipping restore (pass -Force to overwrite).');
  quit(0);
}
if (force && existing.length > 0) {
  for (const oldName of existing) {
    try { db.getCollection(oldName).drop(); } catch (_) {}
  }
}

let totalDocs = 0;
for (const entry of collections) {
  const coll = db.getCollection(entry.name);
  if (force) {
    try { coll.drop(); } catch (_) {}
  }
  if (entry.documents.length > 0) {
    const batchSize = 500;
    for (let i = 0; i < entry.documents.length; i += batchSize) {
      const slice = entry.documents.slice(i, i + batchSize);
      coll.insertMany(slice, { ordered: true });
    }
    totalDocs += entry.documents.length;
  } else {
    try { db.createCollection(entry.name); } catch (_) {}
  }
}
print('[Restore] Restored ' + collections.length + ' collections (' + totalDocs + ' documents) into ' + db.getName());

function updateGameData(collections) {
  const gameCollections = new Set([
    'achievement_template', 'array_head_2_frames', 'bg_item_template', 'caption',
    'clan_task_template', 'drop_rules', 'flag_bag', 'head_avatar', 'img_by_name', 'intrinsic',
    'item_option_template', 'item_template', 'map_template', 'mob_farm_rules', 'mob_template',
    'npc_template', 'options', 'part', 'power_limit', 'radar', 'shop',
    'side_task_template', 'skill_template', 'tab_shop', 'task_main_template',
    'task_sub_template', 'type_item', 'type_sell_item_shop',
  ]);
  const updates = collections.filter(entry => gameCollections.has(entry.name) && entry.documents.length > 0);
  if (updates.length === 0) throw new Error('Snapshot contains no game data to update.');
  for (const entry of updates) {
    const ids = new Set();
    for (const document of entry.documents) {
      if (document == null || typeof document !== 'object' || Array.isArray(document) || document._id == null) {
        throw new Error('Missing document identity in ' + entry.name);
      }
      const id = EJSON.stringify(document._id);
      if (ids.has(id)) throw new Error('Repeated document identity in ' + entry.name);
      ids.add(id);
    }
  }

  const session = db.getMongo().startSession();
  const results = [];
  try {
    session.startTransaction({ writeConcern: { w: 'majority' } });
    const target = session.getDatabase(db.getName());
    for (const entry of updates) {
      const collection = target.getCollection(entry.name);
      let inserted = 0;
      let changed = 0;
      const batchSize = 500;
      for (let offset = 0; offset < entry.documents.length; offset += batchSize) {
        const batch = entry.documents.slice(offset, offset + batchSize);
        const result = collection.bulkWrite(batch.map(document => ({
          replaceOne: { filter: { _id: { $eq: document._id } }, replacement: document, upsert: true },
        })), { ordered: true });
        inserted += result.upsertedCount;
        changed += result.modifiedCount;
      }
      results.push(entry.name + ': +' + inserted + ', updated ' + changed);
    }
    session.commitTransaction();
  } catch (error) {
    try { session.abortTransaction(); } catch (_) {}
    throw error;
  } finally {
    session.endSession();
  }
  for (const result of results) print('[Game Data] ' + result);
  print('[Game Data] Updated ' + results.length + ' collections in ' + db.getName());
}
