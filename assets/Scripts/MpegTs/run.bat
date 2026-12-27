@echo off

"%ERS_FFMPEG_PATH%" -nostdin -threads 1 -hide_banner -loglevel error -nostats -fflags +genpts+discardcorrupt{{ TeletextTimestampFlag }} -readrate 1.0 -readrate_initial_burst 6 -i "%ERS_HLS_URL%" -map 0 -c copy -max_interleave_delta 100000 -muxrate {{ MuxRate }} -pcr_period {{ PcrPeriod }} -metadata service_provider="ErsatzRS" -metadata service_name="%ERS_CHANNEL_NAME%" -f mpegts pipe:1
