-- XMLTV presentation only. Keep existing clip listings on upgrade.
ALTER TABLE "Channel" ADD COLUMN "XmltvBlockNames" INTEGER NOT NULL DEFAULT 0
    CONSTRAINT "CK_Channel_XmltvBlockNames" CHECK ("XmltvBlockNames" IN (0, 1));
