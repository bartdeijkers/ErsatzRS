-- Extend viewer_guide_items.sql only for the admin EPG. Match XMLTV's
-- occurrence identity, independently of the public channel setting.
, NamedWindow AS (
    SELECT pi."PlayoutId", pi."GuideGroup", pi."GuideStart", pi."GuideFinish",
           MIN(pi."Id") AS "FirstId", b."Name" AS "BlockTitle"
    FROM "Playout" p
    -- Keep Block playouts outermost so SQLite probes the PlayoutId index.
    CROSS JOIN "PlayoutItem" pi ON pi."PlayoutId" = p."Id"
    JOIN "TemplateItem" t ON t."Id" = pi."GuideGroup"
    JOIN "Block" b ON b."Id" = t."BlockId"
    LEFT JOIN JukeboxWindow w ON w."PlayoutId" = pi."PlayoutId" AND w."GuideGroup" = pi."GuideGroup"
        AND w."GuideStart" = pi."GuideStart" AND w."GuideFinish" = pi."GuideFinish"
    WHERE p."ScheduleKind" IN (2, 'Block') AND w."FirstId" IS NULL
      AND pi."FillerKind" IN (0, 'None') AND TRIM(b."Name") <> ''
      AND pi."GuideStart" < ?2 AND pi."GuideFinish" > ?1 AND pi."GuideFinish" > pi."GuideStart"
    GROUP BY p."Id", pi."GuideGroup", pi."GuideStart", pi."GuideFinish"
)
SELECT * FROM (
    SELECT pi."PlayoutId", CASE WHEN pi."BlockTitle" IS NOT NULL THEN 'block'
               WHEN n."FirstId" IS NOT NULL THEN 'clip' ELSE 'item' END AS "Kind",
           pi."BlockTitle", pi."Id", pi."Start", pi."Finish", pi."FillerKind"
    FROM ViewerGuideItem pi
    LEFT JOIN NamedWindow n ON n."PlayoutId" = pi."PlayoutId" AND n."GuideGroup" = pi."GuideGroup"
        AND n."GuideStart" = pi."GuideStart" AND n."GuideFinish" = pi."GuideFinish"
    WHERE pi."Finish" > ?1 AND pi."Start" < ?2
    UNION ALL
    SELECT pg."PlayoutId", CASE WHEN EXISTS (
        SELECT 1 FROM NamedWindow n WHERE n."PlayoutId" = pg."PlayoutId"
          AND n."GuideStart" <= pg."Start" AND n."GuideFinish" >= pg."Finish"
    ) THEN 'covered' ELSE 'gap' END, NULL, pg."Id", pg."Start", pg."Finish", -1
    FROM ViewerGuideGap pg
    WHERE pg."Finish" > ?1 AND pg."Start" < ?2
    UNION ALL
    SELECT "PlayoutId", 'named', "BlockTitle", "FirstId", "GuideStart", "GuideFinish", 0
    FROM NamedWindow
)
ORDER BY "PlayoutId", "Start", CASE "Kind" WHEN 'clip' THEN 'item'
    WHEN 'covered' THEN 'gap' ELSE "Kind" END, "Id"
