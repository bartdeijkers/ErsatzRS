-- An audience guide block follows its scheduled window, even when requests
-- replace its clips. Use the actual source keys so mixed schedules keep their
-- ordinary programmes. The playout and the graphics engine still see each clip.
WITH JukeboxWindow AS (
    SELECT pi."PlayoutId", pi."GuideGroup", pi."GuideStart", pi."GuideFinish",
           MIN(pi."Id") AS "FirstId", COALESCE(NULLIF(b."Name", ''), c."Name") AS "Title"
    FROM "JukeboxChannel" j
    JOIN "Channel" c ON c."Id" = j."ChannelId"
    JOIN "Playout" p ON p."ChannelId" = c."Id" AND p."ScheduleKind" IN (2, 'Block')
    JOIN "PlayoutItem" pi ON pi."PlayoutId" = p."Id"
    LEFT JOIN "TemplateItem" t ON t."Id" = pi."GuideGroup"
    LEFT JOIN "Block" b ON b."Id" = t."BlockId"
    LEFT JOIN "Collection" source ON source."Id" = CASE WHEN json_valid(pi."CollectionKey")
        THEN CASE WHEN json_extract(pi."CollectionKey", '$.CollectionType') = 0
            THEN json_extract(pi."CollectionKey", '$.CollectionId') END END
    WHERE pi."GuideStart" IS NOT NULL AND pi."GuideFinish" > pi."GuideStart"
        /* WATCH_PLAYOUT_FILTER */
    GROUP BY pi."PlayoutId", pi."GuideGroup", pi."GuideStart", pi."GuideFinish"
    HAVING COUNT(*) FILTER (WHERE pi."FillerKind" IN (0, 'None')) > 0
       AND COUNT(*) FILTER (WHERE pi."FillerKind" IN (0, 'None') AND
           COALESCE(source."IsJukebox" = 1 OR source."Id" = j."CollectionId", 0) = 0) = 0
), ViewerGuideItem AS (
    SELECT pi."Id", pi."PlayoutId", pi."GuideGroup", pi."GuideStart", pi."GuideFinish",
           CASE WHEN w."FirstId" IS NULL THEN pi."MediaItemId" END AS "MediaItemId",
           COALESCE(w."GuideStart", pi."Start") AS "Start",
           COALESCE(w."GuideFinish", pi."Finish") AS "Finish",
           COALESCE(w."Title", pi."CustomTitle") AS "CustomTitle", w."Title" AS "BlockTitle",
           CASE WHEN w."FirstId" IS NULL THEN pi."FillerKind" ELSE 0 END AS "FillerKind",
           pi."InPoint", pi."OutPoint"
    FROM "PlayoutItem" pi
    LEFT JOIN JukeboxWindow w ON w."PlayoutId" = pi."PlayoutId" AND w."GuideGroup" = pi."GuideGroup"
        AND w."GuideStart" = pi."GuideStart" AND w."GuideFinish" = pi."GuideFinish"
    WHERE w."FirstId" IS NULL OR w."FirstId" = pi."Id"
), ViewerGuideGap AS (
    SELECT pg.* FROM "PlayoutGap" pg WHERE NOT EXISTS (
        SELECT 1 FROM JukeboxWindow w WHERE w."PlayoutId" = pg."PlayoutId"
          AND w."GuideStart" <= pg."Start" AND w."GuideFinish" >= pg."Finish"
    )
)
