// SPDX-License-Identifier: GPL-3.0-only
// The page of FT Station: what the engine says, shown; what the operator does, sent to it.
// Nothing is decided here: the engine marks every decode, says which
// window it goes to and what the automaton does next.
'use strict';

const $ = (id) => document.getElementById(id);

// ---------------------------------------------------------------- language

const STRINGS = {
  en: {
    offline: 'No connection to the program. Trying again…',
    mode: 'Mode', band: 'Band', mhz: 'MHz', hz: 'Hz',
    open_recordings: 'Open recordings…', settings: 'Settings',
    select: 'Select', select_tip: 'Pick it in the folders of the machine the program runs on.',
    up: 'Up', up_tip: 'The folder this one is in', places: 'Places', look_in: 'Look in:',
    file: 'File', view_menu: 'View', decode_menu: 'Decode', settings_menu: 'Settings…',
    delete_saved: 'Delete all *.wav && *.c2 files in SaveDir', confirm_delete: 'Confirm Delete',
    delete_saved_ask: 'Are you sure you want to delete all *.wav and *.c2 files in "%1"?',
    delete_saved_note: 'Only the recordings "Save" made go: other files there stay.',
    yes: 'Yes', no: 'No',
    enable_ap: 'Enable AP',
    wide_graph: 'Wide Graph', wide_graph_tip: 'Shows the waterfall',
    dark_style: 'Use Dark Style',
    agcc: 'AGCc',
    agcc_tip: "AGC compensation: evens out the receiver's gain at the start of each period. For a receiver with its AGC on.",
    save_menu: 'Save', save_none: 'None', save_decoded: 'Save decoded', save_all: 'Save all',
    remove_after_30_days: 'Remove saved files after 30 days',
    all_txt_one: "Don't split ALL.TXT", all_txt_yearly: 'Split ALL.TXT yearly',
    all_txt_monthly: 'Split ALL.TXT monthly', all_txt_off: 'Disable writing of ALL.TXT',
    help_menu: 'Help', about: 'About FT Station', author_role: 'Software engineer',
    disclaimer: 'FT Station comes with no warranty. You use it at your own risk: its author is not liable for any damage its use may cause.',
    band_activity: 'Band Activity', rx_frequency: 'Rx Frequency', number: '#', message: 'Message',
    controls: 'Controls', start: 'Start', start_tip: 'Frequency at left edge of waterfall',
    bins_per_pixel: 'Bins/Pixel', bins_per_pixel_tip: 'Compression factor for frequency scale',
    n_avg: 'N Avg', n_avg_tip: 'Number of FFTs averaged (controls waterfall scrolling rate)',
    palette: 'Palette', palette_tip: 'Select waterfall palette',
    flatten: 'Flatten', flatten_tip: 'Flatten spectral baseline over the band decoded.',
    gain: 'Gain', gain_tip: 'Waterfall gain', zero: 'Zero', zero_tip: 'Waterfall zero',
    time_stamp: 'Time stamp', time_stamp_tip: 'Position of time stamp above each interval line',
    stamp_off: 'Off', stamp_left: 'Left', stamp_right: 'Right', wf_bars: 'Bars', wf_freq: 'Freq',
    spec_current: 'Current', spec_cumulative: 'Cumulative', spec_linear_avg: 'Linear Avg', spec_tip: 'Select data for spectral display',
    smooth: 'Smooth', smooth_tip: 'Smoothing of Linear Average spectrum',
    spec_percent: 'Spec', spec_percent_tip: 'Set fractional size of spectrum in this window.',
    spec_gain: 'Spectrum gain', spec_zero: 'Spectrum zero',
    log_qso: 'Log QSO',
    log_qso_tip: 'Write a QSO into the log: the window shows what goes there, and OK writes it.',
    monitor: 'Monitor', erase: 'Erase', enable_tx: 'Enable Tx', halt_tx: 'Halt Tx',
    stop: 'Stop', stop_tip: 'Stop listening, or playing the recordings.',
    tune: 'Tune', tune_tip: 'Toggle a pure Tx tone On/Off', seconds_left: '%1 s',
    pwr: 'Pwr', pwr_tip: 'Transmit digital gain %1 dB',
    erase_tip: 'Erase right window. Double-click to erase both windows.',
    decode: 'Decode', decode_tip: 'Decode most recent Rx period at QSO Frequency',
    auto_cq: 'Auto CQ', auto_call: 'Auto Call', auto_queue: 'Auto Queue',
    dx_call: 'DX Call', dx_grid: 'DX Grid', reports: 'Reports', sent_rcvd: 'sent %1, rcvd %2',
    // The line under DX Grid, left untranslated.
    bearing: 'Az: %1   %2 km',
    lookup_tip: 'Search for callsign in database.\nRight-click searches for callsign on QRZ.com.',
    add_tip: 'Add callsign and locator to database.\nRight-click searches for callsign on hamqth.com.',
    add_to_call3: 'Add to CALL3.TXT', call3_replace: '%1\nis already in CALL3.TXT, do you wish to replace it?',
    dx_call_tip: 'Callsign of station to be worked', dx_grid_tip: 'Locator of station to be worked',
    report: 'Report', db: 'dB',
    report_tip: 'Signal report: Signal-to-noise ratio in 2500 Hz reference bandwidth (dB).',
    meter_power: 'PWR', meter_power_tip: 'Output power as the rig reads it, of its full power.',
    meter_swr: 'SWR', meter_swr_tip: 'SWR as the rig reads it: yellow over 1.5, red over 2.',
    meter_alc: 'ALC',
    meter_alc_tip: "ALC as the rig reads it, which FT8 is best without. The scale is the rig's: 0 to 1 on most, 0 to 5 on the TS-480.",
    callers: 'Callers', next_caller: 'Next caller', next_caller_tip: 'Answer the first station waiting in the queue',
    caller_tip: 'Double-click: answer this station',
    caller_calling: 'calling', caller_working: 'working', caller_postponed: 'postponed',
    caller_back: 'back', caller_back_roger: 'back, needs RR73', caller_logged: 'logged', caller_gone: 'gone', caller_gone_tried: 'gone, no answer',
    pounce: 'Pounce',
    cq_only: 'CQ only', cq_only_tip: 'CQ messages only.',
    cq_73: 'CQ/73', cq_73_tip: 'CQ or 73 messages only.',
    pounce_tip: 'If this option is selected and a callsign is entered in the DX Call text box, the station is called as soon as it is heard calling CQ or 73. Enable Tx must be on: nothing goes out until then.',
    hold_tx: 'Hold Tx Freq', tx_first: 'Tx even/1st',
    hound_button_tip: 'Toggle FT8 hound mode On/Off.',
    rx_all_freqs: 'Rx All Freqs', rx_all_freqs_tip: 'Decode other Hounds calling above 1000 Hz audio offset',
    hound: 'Hound', hound_tip: 'FT8 DXpedition mode: Hound operator calling the DX.',
    hound_watchdog_label: 'HWD:%1m', special_activity: 'Special operating activity',
    call_info: 'Call info',
    heard_by_tab: 'Heard by', heard_by_ask: 'Ask PSK Reporter',
    heard_by_ask_tip: 'Every five minutes while you transmit, and for ten minutes after, ask pskreporter.info who heard your callsign. Only your callsign goes out. The stations that answer you on the air come here without it.',
    heard_by_setting: 'Ask PSK Reporter who hears me (tab "Heard by")', heard_by_asked: 'asked at %1 UTC',
    heard_by_none: "Nobody in the last half hour. The stations that answer you on the air come here, and with the box ticked PSK Reporter's reports of you.",
    heard_by_summary: 'Stations: %1, countries: %2 in the last 30 minutes', heard_by_farthest: '; the farthest %1, %2 km',
    heard_balance: 'They hear you at %1 dB relative to how you hear them (median; stations: %2)',
    heard_weak: 'They hear you %1 dB worse than you hear them (median; stations: %2). If your power is like theirs, check the audio level and ALC, the antenna and SWR.',
    heard_by_columns: 'UTC|Call|Country|Grid|km|dB|Band|Tx Hz|Via', heard_by_air: 'on the air',
    ignore_tab: 'Ignore', ignored_stations: 'Ignored stations',
    ignored_tip: 'A callsign on this list, put there by Auto ignore or by hand, does not appear in Band Activity unless it calls you, and the automaton neither answers nor calls it. One callsign per row.',
    auto_ignore: 'Auto ignore',
    auto_ignore_tip: 'When the Tx watchdog runs out while Auto Call is calling a station, the station is added to the ignore list.',
    add_station: 'Add station', add_station_tip: 'Add current DX Call to the Ignored stations list.',
    add_to_perm_ignore: 'Add to permaIgnore',
    add_to_perm_ignore_tip: 'Add the current ignore list to the permanent one in the settings (merge-only, never removes).',
    clear: 'Clear', clear_ignore_tip: 'Clear the Ignored stations list: the permanent one is all it holds again.',
    ignore_station: 'Ignore station', ignore_station_tip: 'Add station to the temporary ignore list.',
    others_tab: 'Others', mode_switching: 'Mode switching', smart_mode_switching: 'Smart Mode Switching',
    mode_switching_smart_tip: 'Auto Call for so many periods with nobody to call, then Auto CQ for so many CQs nobody answers, and over again.\n\nLeft-click toggles mode switching.\nRight-click enables Smart Mode Switching.\nSmart mode disables Hold Tx Freq during the Auto Call cycle and runs Auto Slot Finder before the first Auto CQ.',
    mode_now: 'Mode Now', mode_now_tip: 'Immediately switch from Auto CQ to AutoCall.',
    free_freq_auto: 'Auto', free_freq_tip: 'Automatically sets TX frequency by analysing the activity on the band.',
    free_freq_after: 'Find free freq after auto band/mode change', free_freq_wide: 'Wide (200-3000)', free_freq_narrow: 'Narrow (500-2000)',
    free_freq_follow: 'Keep Tx on a quiet frequency', free_freq_follow_tip: 'With Tx enabled and no QSO under way, move the Tx frequency to the quietest place of its half-minute in the waterfall once its own is 10 dB louder. Not with "Hold Tx Freq". "Auto" looks at the waterfall of that half-minute as well.',
    free_freq_hint: 'A click chooses once, now, and the status bar says what and why. A right-click turns "Keep Tx on a quiet frequency" on or off: the button is green while it is on, and with Tx enabled and no QSO under way the Tx frequency then moves on its own when its place gets 10 dB louder than the quietest.',
    free_moved_waterfall: '%1: Tx from %2 to %3 Hz, the quietest place in the waterfall of your half-minute',
    free_stays_waterfall: '%1: Tx stays on %2 Hz, nowhere in the waterfall of your half-minute is notably quieter',
    free_moved_decodes: '%1: Tx from %2 to %3 Hz, clear of the decodes (your half-minute not heard yet)',
    free_stays_decodes: '%1: Tx stays on %2 Hz, no decodes near it (your half-minute not heard yet)',
    free_none: '%1: no free Tx frequency between %2 and %3 Hz',
    filtering: 'Filtering',
    filtering_tip: 'Leaves out of Band Activity and of Auto Call the stations that the tabs Filtering and Prefixes and Min Signal of the tab Others filter. A station calling us and the one in QSO are always shown.',
    alerts_tab: 'Alerts', enable_alerts: 'Enable Audio Alerts',
    enable_alerts_tip: 'Toggle Audio Alerts on/off. Alerts will be played on the default audio device. They are not played while the rig\'s output is that device.',
    audio_alerts: 'Audio Alerts',
    alert_continent: 'New Continent', alert_continent_band: 'New Continent on Band', alert_dxcc: 'New DXCC', alert_dxcc_band: 'New DXCC on Band',
    alert_cq_zone: 'New CQ Zone', alert_cq_zone_band: 'New CQ Zone on Band', alert_itu_zone: 'New ITU Zone', alert_itu_zone_band: 'New ITU Zone on Band',
    alert_grid: 'New Grid', alert_grid_band: 'New Grid on Band', alert_my_call: 'My Call',
    alert_wanted: 'Wanted callsigns, grids, prefixes and directional calls', alert_dx_call: 'DX Call or DX Grid in message', alert_cq: 'CQ in message',
    alert_wanted_tip: 'Wanted callsigns, grids, prefixes and directional calls. This alert category uses the entries from "Highlight orange" and "Highlight blue".',
    test_alerts: 'Test', test_alerts_tip: 'Test the alert sounds.',
    alert_note_1: 'Audio Alerts will be played on the default audio device (usually the loudspeaker of your PC).',
    alert_note_2: 'Ensure that your rig is NOT connected via "Default Device": ft-station does not play them on the device the rig\'s output is.',
    alert_note_3: 'Ensure that you have made meaningful settings on the Colors tab, so that you see which message triggered the alert.',
    alert_note_4: '"Wanted callsigns, grids, prefixes and directional calls" uses the entries from "Highlight orange" and "Highlight blue".',
    alert_note_page: 'This page plays them too while it is open on another computer than the program\'s.',
    new_alerts_tip: 'If a station calling CQ matches the selection, a sound will be played and the station details will be added to the Alerts log.',
    custom_alerts: 'Custom Alerts',
    custom_alerts_tip: 'You can use this text area to define custom criteria for your alerts.\nComma separated strings entered here will be matched against the stations calling CQ.\nThese could be prefixes, suffixes or whole call signs.\nExample: SP,SQ,HF,SQ9FVE,FVE',
    alerts_log: 'Alerts log', alerts_log_tip: 'This text area will show all your alert history.',
    prefixes_tab: 'Prefixes', new_on_band: 'New on band', new_any: 'New',
    new_on_band_tip: 'Only stations with new Call/DXCC/Continent... on band will be shown in the Band Activity window',
    new_any_tip: 'Only stations with new Call/DXCC/Continent... will be shown in the Band Activity window',
    news_call: 'Call', news_dxcc: 'DXCC', news_continent: 'Continent', news_grid: 'Grid', news_cq_zone: 'CQ zone', news_itu_zone: 'ITU zone',
    min_signal: 'Min Signal', min_signal_tip: 'Show only stations with signal stronger than... At -30 it is off.',
    prefix_filter: 'Prefix filter:',
    prefix_filter_tip: 'Control the prefix filtering\n- Off: Prefix filtering off\n- Exclude: Exclude listed prefixes\n- Include: Include listed prefixes only',
    mode_off: 'Off', mode_include: 'Include', mode_exclude: 'Exclude', mode_show_only: 'Show only', mode_prefer: 'Prefer',
    prefix_lines: 'Prefixes by band:',
    prefix_lines_tip: "List of prefixes and DXCC's to be included or excluded from the band activity window.\nPrefixes or DXCC names (prefixed with '+' sign) can be used here.\nEach row can contain entries for one band.\nExample:\n80m:SP,GB,DE\n40m:+poland,+england,+germany",
    cq_dx_from: 'Ignore CQ DX from:', cq_dx_from_tip: 'Use this option to ignore stations calling CQ DX from your continent.',
    cq_targets: 'CQ Targets',
    cq_targets_tip: 'You can include/exclude specific CQ targets here, i.e. CQ EU, CQ SP etc.\nWhen "Show only" is selected, only stations with matching CQ target are shown.\nWhen "Prefer" is selected, matching CQ targets are prioritized over other decodes.',
    cq_target_list_tip: 'Comma separated list of CQ targets.\nExample: NA,AS,JA,TEST,VK',
    filter_callers: 'Apply filtering to stations calling us',
    filter_callers_tip: 'When calling CQ, check if the station responding to us passed our filtering.\nIf not, the program will not respond to them automatically.',
    auto_call_turn: 'AutoCall #', auto_cq_turn: 'Auto CQ #',
    alternate: 'AutoCQ alternate even/odd',
    alternate_tip: 'When Mode Switching is enabled, alternate TX even/odd at the start of each AutoCQ cycle.',
    treat_73: "Treat 73's as CQ",
    treat_73_tip: 'When "CQ Only" selected, include stations calling 73/RR73. Auto Call calls them as it calls a CQ.',
    priority: 'Priority:',
    priority_tip: 'Whom Auto Call calls first. New country first: a new country, then a new square, then the farther, then the stronger. Last decoded: the station decoded last. Signal strength: the strongest. Distance: the farthest.',
    new_country_first: 'New country first', last_decoded: 'Last decoded',
    strongest: 'Signal strength', farthest: 'Distance',
    mode_switch_label: 'MS %1/%2',
    ignore_list: 'Ignore List', permanent_ignore: 'Permanent Ignore list:',
    permanent_ignore_tip: 'These callsigns are put on the ignore list at startup, on “Clear”, and at once when added here.',
    reset_interval: 'List reset interval, minutes:',
    generate: 'Generate Std Msgs', generate_tip: 'Generate standard messages for minimal QSO',
    next: 'Next', next_tip: 'Queue up the next Tx message', next_tx: 'Next %1',
    send_next_tip: 'Send this message in next Tx interval',
    now: 'Now', now_tip: 'Switch to this Tx message NOW',
    free_text_tip: 'Enter a free text message (maximum 13 characters)\nor select a predefined macro from the dropdown list.\nPress ENTER to add the current text to the predefined\nlist. The list can be maintained in Settings (F2).',
    tx1_double_tip: 'Double click to toggle the use of the Tx1 message to start a QSO with a station',
    tx4_double_tip: 'Double-click to toggle between RRR and RR73 messages in Tx4\nRR73 messages should only be used when you are reasonably confident that no message repetitions will be required',
    tx5_double_tip: 'Double-click to reset to the standard 73 message',
    tx5_right_tip: 'Right-click to retain Tx5 free text',
    tx_macros: 'Tx Macros', tx_macros_tip: 'Canned free text messages setup', new_macro: 'New macro',
    tx5_macros: 'Tx5 macros',
    add: 'Add', delete: 'Delete',
    country_filter: 'Country filter:', decodes_hidden: 'Decodes hidden:',
    qsos_sent: 'QSOs sent:', reset_counters: 'Reset counters', lookup: 'Lookup', qrz_lookup: 'Look up on QRZ.com',
    open_hint: 'A folder of WSJT-X “Save all” files, or one .wav file, on the machine the program runs on.',
    realtime: 'At the pace of the air, waterfall and all',
    cancel: 'Cancel', play: 'Play', ok: 'OK',
    log_confirm: 'Click OK to confirm the following QSO:',
    log_call: 'Call', log_start: 'Start', log_end: 'End',
    log_time_tip: 'UTC: day/month/year hours:minutes:seconds',
    log_freq_tip: 'The frequency transmitted on, MHz',
    rpt_sent: 'Rpt Sent', rpt_rcvd: 'Rpt Rcvd', log_grid: 'Grid', log_name: 'Name',
    tx_power: 'Tx power', retain: 'Retain', comments: 'Comments', log_pick: 'QSOs',
    log_no_call: 'Warning: DX Call field is empty.',
    log_bad_time: '%1: day/month/year hours:minutes:seconds, UTC.',
    log_bad_freq: 'Band: the frequency transmitted on, in MHz.',
    log_bad_grid: 'Grid: four or six characters, or none.',
    log_logged: '%1 is in the log already: OK writes the QSO once more.',
    log_logged_waiting: '%1 is in the log already, and goes to the site as soon as its page connects: OK writes the QSO once more.',
    log_complete: 'The exchange is complete: both reports went through.',
    log_no_report: 'The exchange is not complete: their report has not come.',
    log_not_sent: 'The exchange is not complete: our report has not gone out.',
    log_not_acked: 'The exchange is not complete: they have not confirmed our report.',
    log_not_rogered: 'The exchange is not complete: we have not confirmed their report.',
    general: 'General', station_details: 'Station Details', my_call: 'My Call:', my_grid: 'My Grid:',
    display: 'Display', blank_line: 'Blank line between decoding periods',
    blank_line_tip: 'Include a separator line between periods in the band activity window.',
    blank_line_time: 'Show blank line with time stamp',
    blank_line_time_tip: 'Show the separator line between periods with time stamp of the decode period.',
    principal_prefix: 'Show principal prefix instead of country name',
    behavior: 'Behavior', rr73: 'RR73 rather than RRR',
    tx_qsy_allowed: 'Allow Tx frequency changes while transmitting',
    tx_qsy_allowed_tip: 'Some rigs are not able to process CAT commands while transmitting. This means that if you are operating in split mode you may have to uncheck this option.',
    quick_call: 'Double-click on call sets Tx enable', quick_call_tip: 'Automatic transmission mode.',
    clock_group: 'Clock',
    clock_sync: 'Keep time by time servers (SNTP)',
    clock_sync_tip: 'FT8 and FT4 need the clock within a second of UTC. The program asks the servers every 15 minutes and keeps its own time by them: the periods, transmitting, the log. The computer\'s clock is left as it is, so no administrator is needed.',
    time_servers: 'Time servers:',
    time_servers_tip: 'Names of NTP servers, with :port when it is not 123; several are separated by spaces. The one that answers fastest is taken.',
    clock_label: 'Clock %1 s', clock_tip: 'UTC by %1: %2 s from the computer\'s clock',
    clock_asking: 'Clock: asking', clock_no_server: 'Clock: no server',
    tx_watchdog: 'Tx watchdog, minutes:', watchdog_off: '0 is off',
    watchdog_label: 'WD:%1m', runaway: 'Runaway Tx watchdog',
    tune_watchdog: 'Tune watchdog, seconds:',
    audio: 'Audio', soundcard: 'Soundcard', input: 'Input:', output: 'Output:', channel: 'Channel:',
    mono: 'Mono', left: 'Left', right: 'Right', tx_level: 'Tx level, dB:',
    system_default: 'System default',
    save_directory: 'Save Directory', location: 'Location:',
    radio: 'Radio', rig: 'Rig:', rig_none: 'None', cat_control: 'CAT Control',
    host: 'Host:', port: 'Port:', rig_mode_none: 'Leave as is',
    split_operation: 'Split Operation', split_none: 'None', split_none_tip: "Don't use split (not recommended).",
    split_rig: 'Rig', split_rig_tip: 'Use VFO A+B for split operation (works with many rigs, but requires the use of both VFOs).',
    split_fake_it: 'Fake It',
    split_fake_it_tip: 'Use only VFO A for split operation (the program temporarily changes the QRG of your rig during transmission).',
    rig_data: 'Rig Data', pwr_and_swr: 'Read and display PWR and SWR',
    pwr_and_swr_tip: 'Read and display transmit PWR and SWR of your rig. ALC too, where the rig reads it; what it cannot read is not shown.',
    halt_swr: 'Halt Tx when SWR > 2.5', halt_swr_tip: 'Stop transmitting immediately when SWR exceeds 2.5.',
    poll_interval: 'Poll Interval:', poll_suffix: 's',
    poll_interval_tip: 'Interval to poll rig for status. Longer intervals will mean that changes to the rig will take longer to be detected.',
    serial_port: 'Serial Port:', serial_port_tip: 'Serial port used for CAT control.',
    network_server: 'Network Server:',
    network_server_tip: 'Optional hostname and port of network service.\nLeave blank for a sensible default on this machine.\nFormats:\n\thostname:port\n\tIPv4-address:port\n\t[IPv6-address]:port',
    usb_device: 'USB Device:',
    usb_device_tip: 'Optional device identification.\nLeave blank for a sensible default for the rig.\nFormat:\n\t[VID[:PID[:VENDOR[:PRODUCT]]]]',
    serial_port_parameters: 'Serial Port Parameters', baud_rate: 'Baud Rate:',
    baud_rate_tip: 'Serial port data rate which must match the setting of your radio.',
    data_bits: 'Data Bits', data_bits_tip: "Number of data bits used to communicate with your radio's CAT interface (usually eight).",
    default_value: 'Default', seven: 'Seven', eight: 'Eight',
    stop_bits: 'Stop Bits', stop_bits_tip: "Number of stop bits used when communicating with your radio's CAT interface (consult your radio's manual for details).",
    one: 'One', two: 'Two',
    handshake: 'Handshake', handshake_tip: 'Flow control protocol used between this computer and your radio\'s CAT interface (usually "None" but some require "Hardware").',
    handshake_none: 'None', hardware: 'Hardware',
    force_control_lines: 'Force Control Lines', force_control_lines_tip: 'Special control of CAT port control lines.',
    high: 'High', low: 'Low',
    test_cat: 'Test CAT',
    test_cat_tip: 'Attempt to connect to the radio with these settings. The button will turn green if the connection is successful or red if there is a problem.',
    test_ptt: 'Test PTT',
    test_ptt_tip: 'Attempt to activate the transmitter.\nClick again to deactivate. Normally no power should be\noutput since there is no audio being generated at this time.\nCheck that any Tx indication on your radio and/or your\nradio interface behave as expected.',
    ptt_method: 'PTT Method',
    vox_tip: "No PTT activation, instead the radio's automatic VOX is used to key the transmitter. Use this if you have no radio interface hardware.",
    dtr_tip: "Use the RS-232 DTR control line to toggle your radio's PTT, requires hardware to interface the line. Some commercial interface units also use this method. The DTR control line of the CAT serial port may be used for this or a DTR control line on a different serial port may be used.",
    cat_tip: 'Some radios support PTT via CAT commands,\nuse this option if your radio supports it and you have no\nother hardware interface for PTT.',
    rts_tip: "Use the RS-232 RTS control line to toggle your radio's PTT, requires hardware to interface the line. Some commercial interface units also use this method. The RTS control line of the CAT serial port may be used for this or a RTS control line on a different serial port may be used. Note that this option is not available on the CAT serial port when hardware flow control is used.",
    ptt_port_tip: 'Select the RS-232 serial port utilised for PTT control, this option is available when DTR or RTS is selected above as a transmit method. This port can be the same one as the one used for CAT control.',
    the_cat_port: 'the CAT port',
    audio_source: 'Transmit Audio Source',
    audio_source_tip: 'Some radios can select the audio input using a CAT command,\nthis setting allows you to select which audio input will be used\n(if it is available then generally the Rear/Data option is best).',
    hamlib_library: 'Hamlib library:',
    hamlib_library_tip: "Where the Hamlib library is. Empty for the one Update Hamlib installed, or else where the system keeps it; WSJT-X's own will do (libhamlib-4.dll in its bin folder on Windows).",
    hamlib_missing: 'No Hamlib library (%1): Hamlib NET rigctl and VOX only.',
    hamlib_missing_omnirig: 'No Hamlib library (%1): Hamlib NET rigctl, OmniRig and VOX only.',
    in_use: 'In use:',
    update_hamlib: 'Update Hamlib',
    update_hamlib_tip: "Download Hamlib %1, the release this program was tried with, from Hamlib's own releases, and check it by its SHA256. It is used from the program's next start, while Hamlib library is empty; the library in use now stays where it is.",
    revert_update: 'Revert Update',
    revert_update_tip: "Go back to the library the update replaced, from the program's next start.",
    backed_up: 'Backed up:',
    backed_up_none: 'none',
    downloading: 'Downloading…',
    after_restart: "Used from the program's next start.",
    colors: 'Colors', decode_highlighting: 'Decode Highlighting',
    kind_cq: 'CQ in message', kind_my_call: 'My Call in message', kind_tx: 'Transmitted message',
    kind_dxcc: 'New DXCC', kind_dxcc_band: 'New DXCC on Band',
    kind_grid: 'New Grid', kind_grid_band: 'New Grid on Band',
    kind_call: 'New Call', kind_call_band: 'New Call on Band',
    kind_continent: 'New Continent', kind_continent_band: 'New Continent on Band',
    kind_cq_zone: 'New CQ Zone', kind_cq_zone_band: 'New CQ Zone on Band',
    kind_itu_zone: 'New ITU Zone', kind_itu_zone_band: 'New ITU Zone on Band',
    fg_unset: 'f/g unset', bg_unset: 'b/g unset',
    highlighting_tip: 'Enable or disable using the check boxes and right-click an item to change or unset the foreground color, background color, or reset the item to default values. Drag and drop the items to change their priority, higher in the list is higher in priority.\n\nNote that each foreground or background color may be either set or unset, unset means that it is not allocated for that item\'s type and lower priority items may apply.',
    foreground_color: 'Foreground color ...', unset_foreground: 'Unset foreground color',
    background_color: 'Background color ...', unset_background: 'Unset background color',
    reset_item: 'Reset this item to defaults',
    reset_1: 'Reset Highlighting to Default 1', reset_2: 'Reset Highlighting to Default 2',
    reset_tip: 'Push to reset all highlight items above to default values and priorities.',
    rescan_log: 'Rescan ADIF Log', rescan_log_tip: 'Click to scan the ADIF log again for worked before information',
    by_mode: 'Highlight by Mode', by_mode_tip: 'Check to indicate new DXCC entities, grid squares, and callsigns per mode.',
    only_fields: 'Only grid Fields sought', only_fields_tip: 'Check for grid highlighting to only apply to unworked grid fields',
    wae: 'Include extra WAE entities', also_73: 'Highlight also messages with 73 or RR73',
    highlight_orange: 'Highlight orange:', highlight_blue: 'Highlight blue:',
    highlight_orange_tip: 'Highlight callsigns or grids with orange background color. Callsigns and/or grids must be separated by a comma, and there must be a comma after each callsign.\nA prefix of two or three characters ends with a semicolon (SP;), and a CQ target stands between commas (,EU,).',
    highlight_blue_tip: 'Highlight callsigns or grids with blue background color. Callsigns and/or grids must be separated by a comma, and there must be a comma after each callsign.\nA prefix of two or three characters ends with a semicolon (SP;), and a CQ target stands between commas (,EU,).',
    advanced: 'Advanced', decoding: 'Decoding', depth: 'Fast phase:', preset: 'Background:',
    fast: 'Fast', normal: 'Normal', deep: 'Deep',
    economy: 'Economy', recommended: 'Recommended', maximum: 'Maximum',
    band_from: 'From, Hz:', band_to: 'To, Hz:',
    reporting: 'Reporting', network_services: 'Network Services',
    psk: 'Enable PSK Reporter Spotting', antenna: 'Antenna:',
    udp_group: 'UDP Server', udp_server: 'UDP Server:', udp_port: 'UDP Server port number:',
    accept_udp: 'Accept UDP requests',
    secondary_udp: 'Secondary UDP Server', adif_broadcast_enabled: 'Enable logged contact ADIF broadcast',
    server_name: 'Server name or IP address:', server_port: 'Server port number:',
    web_group: 'Web Interface', web_lan: 'Open this page to the local network',
    web_lan_hint: 'The status line then shows the address for the other devices. Whoever opens the page controls the station, transmitting included.',
    web_lan_tip: 'Off: the page is served to this machine only. On: to the machines of the local network too, at this machine\'s address and the same port. Started with --listen, the program serves the address named there and this changes nothing. The window build serves the page only while this is on.',
    web_names: 'Names in the network:',
    web_names_tip: 'Names the page is opened by besides this machine\'s address, such as the one a proxy of the network gives it (ft.lan); several are separated by spaces. By a name not here the page does not open, so that a site of the internet cannot reach the station by a name of its own.',
    filter_tab: 'Country Filter', country_filter_group: 'Country filter',
    filter_exclude: 'Exclude: hide the excluded countries and never work them',
    filter_hunt: 'Hunt: show only the wanted countries',
    filter_continents: 'Only the continents:',
    continents: ['Africa', 'Antarctica', 'Asia', 'Europe', 'N. America', 'Oceania', 'S. America'],
    filter_explained: 'Decides by DXCC entity, not by matching text. A country is on one list at most. An excluded country is hidden from Band Activity and from Rx Frequency, is not passed to other programs over UDP, and is not worked: auto-sequencing will not answer it whatever it sends, it is not taken into DX Call, and no message goes out to it. Its stations are excluded wherever they work from, by their home callsign: with the United States excluded, so are DL/K1ABC in Germany and K1ABC/MM at sea. A hunt shows only the wanted countries and comes first: switch it off, and the exclusions hide what they hid before. A hunt and the continents only hide, and go by where a station works: auto-sequencing starts nothing with a station they hide, a QSO under way goes on, and such a station can still be called by hand. They hide as well a decode whose country cannot be established — free text, an unresolved <...> callsign.',
    find_country: 'Type to find a country…',
    show_all: 'All', show_excluded: 'Excluded: %1', show_wanted: 'Wanted: %1',
    untick_shown: 'Untick the shown',
    col_exclude: 'Exclude', col_hunt: 'Hunt', col_country: 'Country',
    exclude_country: 'Exclude: %1', hunt_country: 'Hunt: %1',
    not_in_cty: '%1 — not in cty.dat',
    no_cty: 'There is no cty.dat, so there are no countries to tick, and the filter cannot tell one from another.',
    hunt_empty: 'The hunt does nothing until a country is wanted.',
    quick_exclude: 'Exclude (%1)',
    quick_exclude_tip: 'Hide the excluded countries and never work them. The lists are in Settings, Country Filter.',
    quick_hunt: 'Hunt (%1)',
    quick_hunt_tip: 'Show only the wanted countries. Switched off, it leaves the exclusions as they are.',
    quick_continents: 'Continents:',
    quick_continents_tip: 'Show only the continents pressed; with none pressed, all of them.',
    site_tab: 'Award Site', callbook_tab: 'Callbook', automation_tab: 'Automation', site_enabled: 'Send logged QSOs to uahamaward.com',
    websocket_port: 'WebSocket port:',
    language_tab: 'Language', language: 'Interface language:',
    off: 'off',
    qrz_user: 'QRZ.com user:', password: 'Password:',
    config_dir: 'Settings, the log and cty.dat are in %1',
    receiving: 'Receiving', playback: 'Playing recordings', monitor_off: 'Not listening',
    tx_status: 'Tx: %1', last_tx: 'Last Tx: %1', simulated: '(a recording: nothing goes out)',
    rig_none_status: 'Rig: none', rig_connected: 'Rig: %1 MHz', rig_off: 'Rig: no connection',
    clipping: 'clipping %1 %',
    filter_status: 'Filter: %1 (%2 hidden)',
    status_hunting: 'hunt %1', status_excluding: 'excluding %1',
    site_connected: 'UaHam: connected, %1 sent', site_waiting: 'UaHam: waiting on %1', site_unsent: ', %1 not sent yet',
    connected_on_port: 'connected on port %1', waiting_on_port: 'waiting for a browser on port %1',
    site_error: 'error: %1',
    add_qrz: 'Add a QRZ.com account under Settings → Callbook to see who this is.',
    open_qrz: 'Open on qrz.com', qrz_failed: 'QRZ.com: %1',
    logged: 'QSO with %1 logged', logged_simulated: 'QSO with %1 complete (a recording: not logged)',
    playback_done: 'Recordings played',
    new_entity: 'new country', new_square: 'new square', worked_before: 'worked before',
    cq_elsewhere: 'a CQ for others', background_wave: 'found after the reply deadline',
    low_confidence: 'found with part of it taken as known, and fits the signal poorly',
    doubt_square: 'the square is not in the country of the callsign: most likely nobody sent this',
    doubt_no_country: 'no country has this callsign: most likely nobody sent this',
    doubt_hash_square: 'a square from a callsign heard only as a hash: most likely nobody sent this',
    doubt_rover: 'a rover, /R, works VHF contests, not this band: most likely nobody sent this',
    doubt_free_text: 'free text of thirteen characters with no space: most likely nobody sent this',
    doubt_telemetry: 'telemetry, which is hardly ever sent on the air: most likely nobody sent this',
    doubt_contest: "a contest's exchange from a callsign not heard otherwise: outside a contest most likely nobody sent this",
    doubt_hash_fox: "a DXpedition's message from a Fox heard only as a hash: most likely nobody sent this",
    set_call: 'Set My Call and My Grid in Settings.',
  },
  uk: {
    offline: 'Немає зв’язку з програмою. Пробую ще…',
    mode: 'Режим', band: 'Діапазон', mhz: 'МГц', hz: 'Гц',
    open_recordings: 'Відкрити записи…', settings: 'Налаштування',
    select: 'Обрати', select_tip: 'Вибрати серед тек машини, на якій працює програма.',
    up: 'Вгору', up_tip: 'Тека, в якій лежить ця', places: 'Місця', look_in: 'Шукати в:',
    file: 'Файл', view_menu: 'Вигляд', decode_menu: 'Декодування', settings_menu: 'Налаштування…',
    delete_saved: 'Видалити всі файли *.wav і *.c2 з каталогу збереження', confirm_delete: 'Підтвердіть видалення',
    delete_saved_ask: 'Ви впевнені, що хочете видалити всі файли *.wav і *.c2 з «%1»?',
    delete_saved_note: 'Видаляються лише записи, які зробило «Збереження»: інші файли там лишаються.',
    yes: 'Так', no: 'Ні',
    lookup_tip: 'Шукати позивний у базі.\nПравий клік шукає позивний на QRZ.com.',
    add_tip: 'Додати позивний і локатор до бази.\nПравий клік шукає позивний на hamqth.com.',
    add_to_call3: 'Додати до CALL3.TXT', call3_replace: '%1\nвже є в CALL3.TXT; замінити?',
    enable_ap: 'Апріорне декодування',
    wide_graph: 'Широкий графік', wide_graph_tip: 'Показує водоспад',
    dark_style: 'Темне оформлення',
    agcc: 'AGCc',
    agcc_tip: 'Компенсація АРУ: вирівнює підсилення приймача на початку кожного періоду. Для приймача з увімкненою АРУ.',
    save_menu: 'Зберегти', save_none: 'Немає', save_decoded: 'Зберегти декодовані', save_all: 'Зберегти все',
    remove_after_30_days: 'Видаляти збережені файли через 30 днів',
    all_txt_one: 'Не розділяти ALL.TXT', all_txt_yearly: 'Розділяти ALL.TXT щороку',
    all_txt_monthly: 'Розділяти ALL.TXT щомісяця', all_txt_off: 'Не вести ALL.TXT',
    help_menu: 'Довідка', about: 'Про FT Station', author_role: 'Розробник програмного забезпечення',
    disclaimer: 'FT Station надається без жодних гарантій. Ви користуєтеся нею на власний ризик: автор не несе відповідальності за будь-яку шкоду від її використання.',
    band_activity: 'Активність на діапазоні', rx_frequency: 'Частота прийому', number: '№', message: 'Повідомлення',
    controls: 'Керування', start: 'Початок', start_tip: 'Частота на лівому краю водоспаду',
    bins_per_pixel: 'Bins/Pixel', bins_per_pixel_tip: 'Коефіцієнт стиснення шкали частот',
    n_avg: 'Усер. N', n_avg_tip: 'Скільки перетворень Фур’є усереднюється (задає швидкість прокрутки водоспаду)',
    palette: 'Палітра', palette_tip: 'Оберіть палітру водоспаду',
    flatten: 'Вирівняти', flatten_tip: 'Вирівняти основу спектра в смузі, яку декодуємо',
    gain: 'Підсилення', gain_tip: 'Підсилення водоспаду', zero: 'Нуль', zero_tip: 'Нуль водоспаду',
    time_stamp: 'Позначка часу', time_stamp_tip: 'Розташування позначки часу над лінією кожного інтервалу',
    stamp_off: 'Вимк.', stamp_left: 'Лівий', stamp_right: 'Правий', wf_bars: 'Смуги', wf_freq: 'Частота',
    spec_current: 'Поточний', spec_cumulative: 'Накопичений', spec_linear_avg: 'Лінійне усер.', spec_tip: 'Оберіть дані для показу спектра',
    smooth: 'Згладж.', smooth_tip: 'Згладжування спектра лінійного усереднення',
    spec_percent: 'Спектр', spec_percent_tip: 'Задайте, яку частку вікна займає спектр.',
    spec_gain: 'Підсилення спектра', spec_zero: 'Нуль спектра',
    log_qso: 'Записати QSO',
    log_qso_tip: 'Записати зв’язок у журнал: вікно покаже, що туди піде, а «Гаразд» запише.',
    monitor: 'Прослуховування', erase: 'Очистити',
    erase_tip: 'Очистити праве вікно. Подвійний клік очищає обидва.',
    decode: 'Декодувати', decode_tip: 'Декодувати останній період прийому на частоті зв\'язку',
    enable_tx: 'Дозволити передачу', halt_tx: 'Припинити передачу',
    stop: 'Стоп', stop_tip: 'Перестати слухати чи відтворювати записи.',
    tune: 'Налаштування тоном', tune_tip: 'Увімкнути або вимкнути чистий тон передачі',
    seconds_left: '%1 с', pwr: 'Пот.', pwr_tip: 'Цифрове підсилення при передачі %1 дБ',
    auto_cq: 'Авто CQ', auto_call: 'Автовиклик', auto_queue: 'Авточерга',
    dx_call: 'Позивний DX', dx_grid: 'Локатор DX', reports: 'Рапорти',
    sent_rcvd: 'надіслано %1, отримано %2',
    bearing: 'Az: %1   %2 km',
    dx_call_tip: 'Позивний станції, з якою проводиться зв’язок',
    dx_grid_tip: 'Локатор станції, з якою проводиться зв’язок',
    report: 'Рапорт', db: 'дБ',
    report_tip: 'Рапорт: відношення сигнал/шум у смузі 2500 Гц (дБ).',
    meter_power: 'Пот.', meter_power_tip: 'Вихідна потужність, як її читає трансивер, частка повної.',
    meter_swr: 'КСХ', meter_swr_tip: 'КСХ, як його читає трансивер: жовтий понад 1,5, червоний понад 2.',
    meter_alc: 'ALC',
    meter_alc_tip: 'ALC, як її читає трансивер; FT8 найкраще без неї. Шкала — трансивера: 0–1 у більшості, 0–5 у TS-480.',
    callers: 'Черга', next_caller: 'Наступна станція', next_caller_tip: 'Відповісти першій станції, що чекає в черзі',
    caller_tip: 'Подвійний клік: відповісти цій станції',
    caller_calling: 'кличе', caller_working: 'працюю', caller_postponed: 'відкладено',
    caller_back: 'повернувся', caller_back_roger: 'повернувся, чекає RR73', caller_logged: 'записано', caller_gone: 'пішов', caller_gone_tried: 'пішов, не відповів',
    pounce: 'Полювання',
    cq_only: 'Лише CQ', cq_only_tip: 'Лише повідомлення CQ.',
    cq_73: 'CQ/73', cq_73_tip: 'Лише повідомлення CQ або 73.',
    pounce_tip: 'Якщо позначено й у полі «Позивний DX» є позивний, станцію почнуть кликати, щойно почують її CQ чи 73. Передачу має бути дозволено: доти нічого не йде в ефір.',
    hold_tx: 'Утримувати частоту передачі', tx_first: 'Передача в парні/1-ші',
    hound_button_tip: 'Увімкнути або вимкнути режим мисливця FT8.',
    rx_all_freqs: 'Приймати всі частоти', rx_all_freqs_tip: 'Декодувати інших мисливців, що викликають вище 1000 Гц',
    hound: 'Мисливець', hound_tip: 'Режим експедиції FT8: мисливець, який викликає експедицію.',
    hound_watchdog_label: 'HWD:%1m', special_activity: 'Особлива активність',
    call_info: 'Дані позивного',
    heard_by_tab: 'Мене чують', heard_by_ask: 'Питати PSK Reporter',
    heard_by_ask_tip: "Кожні п'ять хвилин, поки ви передаєте, і ще десять хвилин після, питати pskreporter.info, хто почув ваш позивний. Іде лише позивний. Станції, що відповідають вам в ефірі, з'являються тут і без цього.",
    heard_by_setting: 'Питати PSK Reporter, хто мене чує (вкладка «Мене чують»)', heard_by_asked: 'запитано о %1 UTC',
    heard_by_none: "За останні пів години нікого. Тут з'являються станції, що відповідають вам в ефірі, а з прапорцем — ще й звіти PSK Reporter про вас.",
    heard_by_summary: 'Станцій: %1, країн: %2 за останні 30 хвилин', heard_by_farthest: '; найдальша %1, %2 км',
    heard_balance: 'Вас чують на %1 дБ відносно того, як ви чуєте їх (медіана; станцій: %2)',
    heard_weak: 'Вас чують на %1 дБ гірше, ніж ви їх (медіана; станцій: %2). Якщо потужність у вас як у них, перевірте рівень звуку й ALC, антену та КСХ.',
    heard_by_columns: 'UTC|Позивний|Країна|Квадрат|км|дБ|Діапазон|Tx Гц|Звідки', heard_by_air: 'в ефірі',
    ignore_tab: 'Ігнорувати', ignored_stations: 'Ігноровані станції',
    ignored_tip: 'Позивного з цього списку, доданого вручну чи «Ігнорувати автоматично», немає в «Активності на діапазоні», хіба що він кличе вас; автомат йому не відповідає й не кличе його. Один позивний у рядку.',
    auto_ignore: 'Ігнорувати автоматично',
    auto_ignore_tip: 'Коли сторож передачі спрацює під час автовиклику, станцію, яку кликали, буде додано до списку ігнорованих.',
    add_station: 'Додати станцію', add_station_tip: 'Додати позивний із поля «Позивний DX» до списку ігнорованих станцій.',
    add_to_perm_ignore: 'Додати до постійного списку',
    add_to_perm_ignore_tip: 'Додати поточний список до постійного в налаштуваннях (лише додає, нічого не видаляє).',
    clear: 'Очистити', clear_ignore_tip: 'Очистити список ігнорованих: у ньому знову лише постійний список.',
    ignore_station: 'Ігнорувати станцію', ignore_station_tip: 'Додати станцію до тимчасового списку ігнорованих.',
    others_tab: 'Інше', mode_switching: 'Перемикання режимів', smart_mode_switching: 'Розумне перемикання режимів',
    mode_switching_smart_tip: 'Автовиклик стільки періодів, скільки в ньому нема кого кликати, потім Авто-CQ стільки CQ, на які ніхто не відповів, і знову.\n\nЛівий клік вмикає й вимикає перемикання режимів.\nПравий клік вмикає розумне перемикання.\nУ ньому автовиклик не тримає частоту Tx, а перед першим авто-CQ програма шукає вільну частоту.',
    mode_now: 'Режим зараз', mode_now_tip: 'Одразу перемкнути з авто-CQ на автовиклик.',
    free_freq_auto: 'Автоматично', free_freq_tip: 'Сама ставить частоту Tx, дивлячись на активність у діапазоні.',
    free_freq_after: 'Шукати вільну частоту після автоматичної зміни діапазону чи режиму', free_freq_wide: 'Широко (200–3000)', free_freq_narrow: 'Вузько (500–2000)',
    free_freq_follow: 'Тримати Tx на тихій частоті', free_freq_follow_tip: 'Коли передачу дозволено й QSO не йде, переносити частоту Tx на найтихіше місце водоспаду її половини хвилини, щойно її власне стане на 10 дБ гучнішим. Не з «Утримувати частоту передачі». «Автоматично» теж дивиться на водоспад цієї половини хвилини.',
    free_freq_hint: 'Клік вибирає один раз, зараз, а рядок стану каже, що вибрано й чому. Правий клік вмикає чи вимикає «Тримати Tx на тихій частоті»: поки ввімкнено, кнопка зелена, і коли передачу дозволено, а QSO не йде, частота Tx сама переходить, щойно її місце стане на 10 дБ гучнішим за найтихіше.',
    free_moved_waterfall: '%1: Tx з %2 на %3 Гц, найтихіше місце водоспаду вашої половини хвилини',
    free_stays_waterfall: '%1: Tx лишається на %2 Гц, помітно тихішого місця у водоспаді вашої половини хвилини немає',
    free_moved_decodes: '%1: Tx з %2 на %3 Гц, подалі від декодів (вашої половини хвилини ще не чути)',
    free_stays_decodes: '%1: Tx лишається на %2 Гц, поруч немає декодів (вашої половини хвилини ще не чути)',
    free_none: '%1: вільної частоти Tx між %2 і %3 Гц немає',
    filtering: 'Фільтрування',
    filtering_tip: 'Прибирає з «Активності діапазону» й з автовиклику станції, які відсіюють вкладки «Фільтрування» й «Префікси» та «Найменший сигнал» на вкладці «Інше». Станцію, що кличе нас, і ту, з якою QSO, видно завжди.',
    alerts_tab: 'Сповіщення', enable_alerts: 'Увімкнути звукові сповіщення',
    enable_alerts_tip: 'Увімкнути або вимкнути звукові сповіщення. Вони відтворюватимуться на типовому звуковому пристрої. Поки на ньому вихід трансивера, вони не звучать.',
    audio_alerts: 'Звукові сповіщення',
    alert_continent: 'Новий континент', alert_continent_band: 'Новий континент на діапазоні', alert_dxcc: 'Нова країна', alert_dxcc_band: 'Нова країна на діапазоні',
    alert_cq_zone: 'Нова зона CQ', alert_cq_zone_band: 'Нова зона CQ на діапазоні', alert_itu_zone: 'Нова зона ITU', alert_itu_zone_band: 'Нова зона ITU на діапазоні',
    alert_grid: 'Новий локатор', alert_grid_band: 'Новий локатор на діапазоні', alert_my_call: 'My Call',
    alert_wanted: 'Потрібні позивні, локатори, префікси й спрямовані виклики', alert_dx_call: 'Позивний або локатор DX у повідомленні', alert_cq: 'CQ у повідомленні',
    alert_wanted_tip: 'Потрібні позивні, локатори, префікси й спрямовані виклики. Це сповіщення бере записи з полів виділення помаранчевим і синім.',
    test_alerts: 'Test', test_alerts_tip: 'Перевірити звуки сповіщень.',
    alert_note_1: 'Звукові сповіщення відтворюватимуться на типовому звуковому пристрої (зазвичай це динамік комп\'ютера).',
    alert_note_2: 'Переконайтеся, що ваш трансивер НЕ під\'єднано через «Пристрій за замовчуванням»: на пристрої виходу трансивера ft-station їх не відтворює.',
    alert_note_3: 'Переконайтеся, що на вкладці кольорів зроблено осмислені налаштування — тоді буде видно, яке саме повідомлення викликало звукове сповіщення.',
    alert_note_4: '«Потрібні позивні, локатори, префікси й спрямовані виклики» бере записи з полів «Виділяти помаранчевим» і «Виділяти синім».',
    alert_note_page: 'Ця сторінка відтворює їх і сама, поки відкрита на іншому комп\'ютері, ніж програма.',
    new_alerts_tip: 'Якщо станція, що кличе CQ, відповідає вибраному, пролунає звук, а станція потрапить у журнал сповіщень.',
    custom_alerts: 'Власні сповіщення',
    custom_alerts_tip: 'Тут можна задати власні умови сповіщень.\nРядки через кому порівнюються з позивними станцій, що кличуть CQ.\nЦе можуть бути префікси, суфікси чи цілі позивні.\nПриклад: SP,SQ,HF,SQ9FVE,FVE',
    alerts_log: 'Журнал сповіщень', alerts_log_tip: 'Тут видно всю історію сповіщень.',
    prefixes_tab: 'Префікси', new_on_band: 'Нові на діапазоні', new_any: 'Нові',
    new_on_band_tip: 'У вікні «Активність діапазону» буде видно лише станції з новим на цьому діапазоні позивним, DXCC, континентом…',
    new_any_tip: 'У вікні «Активність діапазону» буде видно лише станції з новим позивним, DXCC, континентом…',
    news_call: 'Позивний', news_dxcc: 'DXCC', news_continent: 'Континент', news_grid: 'Локатор', news_cq_zone: 'Зона CQ', news_itu_zone: 'Зона ITU',
    min_signal: 'Найменший сигнал', min_signal_tip: 'Показувати лише станції із сигналом, сильнішим за… На -30 вимкнено.',
    prefix_filter: 'Фільтр префіксів:',
    prefix_filter_tip: 'Фільтрування за префіксами\n- Вимк.: не фільтрувати\n- Виключити: прибрати перелічені префікси\n- Включити: лишити тільки перелічені префікси',
    mode_off: 'Вимк.', mode_include: 'Включити', mode_exclude: 'Виключити', mode_show_only: 'Лише', mode_prefer: 'Перевага',
    prefix_lines: 'Префікси за діапазонами:',
    prefix_lines_tip: 'Префікси й країни DXCC, яких лишити чи прибрати з вікна «Активність діапазону».\nМожна писати префікси або назви країн, перед назвою — знак «+».\nОдин рядок — один діапазон.\nПриклад:\n80m:SP,GB,DE\n40m:+poland,+england,+germany',
    cq_dx_from: 'Ігнорувати CQ DX від:', cq_dx_from_tip: 'Так можна не бачити станцій вашого континенту, що кличуть CQ DX.',
    cq_targets: 'Цілі CQ',
    cq_targets_tip: 'Тут можна включити чи виключити окремі цілі CQ: CQ EU, CQ SP тощо.\n«Лише» показує тільки станції з такою ціллю CQ.\n«Перевага» ставить такі цілі CQ попереду інших декодів.',
    cq_target_list_tip: 'Цілі CQ через кому.\nПриклад: NA,AS,JA,TEST,VK',
    filter_callers: 'Застосовувати фільтри до тих, хто нас викликає',
    filter_callers_tip: 'Коли ми кличемо CQ, перевіряти, чи пройшла наші фільтри станція, що відповіла.\nЯкщо ні, програма сама їй не відповідатиме.',
    auto_call_turn: 'Автовиклик №', auto_cq_turn: 'Авто-CQ №',
    alternate: 'Авто-CQ чергувати парні/непарні',
    alternate_tip: 'Коли перемикання режимів увімкнене, кожен цикл Авто-CQ передає в інші періоди, ніж попередній.',
    treat_73: 'Вважати 73 за CQ',
    treat_73_tip: 'Коли вибрано «Лише CQ», показувати й станції, що передають 73/RR73. Автовиклик кличе їх так само, як тих, хто кличе CQ.',
    priority: 'Пріоритет:',
    priority_tip: 'Кого автовиклик кличе першим. Спершу нова країна: нова країна, далі новий квадрат, далі дальша станція, далі сильніша. Останній декодований: станцію, декодовану останньою. Сила сигналу: найсильнішу. Відстань: найдальшу.',
    new_country_first: 'Спершу нова країна', last_decoded: 'Останній декодований',
    strongest: 'Сила сигналу', farthest: 'Відстань',
    mode_switch_label: 'MS %1/%2',
    ignore_list: 'Список ігнорованих', permanent_ignore: 'Постійний список ігнорованих:',
    permanent_ignore_tip: 'Ці позивні потрапляють до списку ігнорованих під час запуску, після «Очистити» і одразу, щойно їх тут додано.',
    reset_interval: 'Інтервал скидання списку, хвилин:',
    generate: 'Стандартні повідомлення', generate_tip: 'Створити стандартні повідомлення для мінімального QSO',
    next: 'Наступне', next_tip: 'Поставити в чергу наступне повідомлення', next_tx: 'Наступне %1',
    send_next_tip: 'Надіслати це повідомлення в наступному інтервалі передачі',
    now: 'Зараз', now_tip: 'Перемкнутися на це повідомлення ЗАРАЗ',
    tx1_double_tip: 'Подвійний клік вмикає або вимикає початок QSO з повідомлення Tx1',
    tx4_double_tip: 'Подвійний клік перемикає між RRR і RR73 у Tx4\nRR73 варто слати, лише коли ви досить певні, що повторів не знадобиться',
    tx5_double_tip: 'Подвійний клік повертає стандартне повідомлення 73',
    tx5_right_tip: 'Правий клік утримує вільний текст Tx5',
    tx_macros: 'Макроси передачі', tx_macros_tip: 'Налаштування заготовлених повідомлень довільним текстом',
    new_macro: 'Новий макрос', add: 'Додати', delete: 'Видалити', tx5_macros: 'Макроси Tx5',
    free_text_tip: 'Введіть довільне повідомлення (не більше 13 символів)\nабо оберіть готовий макрос зі списку.\nENTER додає введене до списку макросів.\nСписок ведеться в налаштуваннях (F2).',
    country_filter: 'Фільтр країн:', decodes_hidden: 'Приховано декодів:',
    qsos_sent: 'Надіслано QSO:', reset_counters: 'Скинути лічильники', lookup: 'Пошук', qrz_lookup: 'Шукати на QRZ.com',
    open_hint: 'Тека з файлами «Зберегти все» WSJT-X або один файл .wav на машині, де працює програма.',
    realtime: 'У темпі ефіру, з водоспадом',
    cancel: 'Скасувати', play: 'Відтворити', ok: 'Гаразд',
    log_confirm: 'Натисніть «Гаразд», щоб підтвердити зв’язок:',
    log_call: 'Позивний', log_start: 'Початок', log_end: 'Кінець',
    log_time_tip: 'UTC: день/місяць/рік години:хвилини:секунди',
    log_freq_tip: 'Частота передачі, МГц',
    rpt_sent: 'Рапорт надано', rpt_rcvd: 'Рапорт отримано', log_grid: 'Локатор', log_name: 'Ім’я',
    tx_power: 'Потужність', retain: 'Зберігати', comments: 'Коментар', log_pick: 'Зв’язки',
    log_no_call: 'Увага: поле позивного DX порожнє.',
    log_bad_time: '%1: день/місяць/рік години:хвилини:секунди, UTC.',
    log_bad_freq: 'Діапазон: частота передачі в МГц.',
    log_bad_grid: 'Локатор: чотири чи шість знаків або жодного.',
    log_logged: '%1 уже в журналі: «Гаразд» запише зв’язок ще раз.',
    log_logged_waiting: '%1 уже в журналі й піде на сайт, щойно підключиться його сторінка: «Гаразд» запише зв’язок ще раз.',
    log_complete: 'Обмін завершено: обидва рапорти пройшли.',
    log_no_report: 'Обмін не завершено: їхній рапорт не надійшов.',
    log_not_sent: 'Обмін не завершено: наш рапорт не пішов.',
    log_not_acked: 'Обмін не завершено: вони не підтвердили наш рапорт.',
    log_not_rogered: 'Обмін не завершено: ми не підтвердили їхній рапорт.',
    general: 'Загальні', station_details: 'Дані станції', my_call: 'Мій позивний:', my_grid: 'Мій локатор:',
    display: 'Відображення', blank_line: 'Порожній рядок між періодами декодування',
    blank_line_tip: 'Додавати рядок-роздільник між періодами у вікні активності діапазону.',
    blank_line_time: 'Порожній рядок із позначкою часу',
    blank_line_time_tip: 'Показувати в рядку-роздільнику час періоду декодування.',
    principal_prefix: 'Показувати основний префікс замість назви країни',
    behavior: 'Поведінка', rr73: 'RR73 замість RRR',
    tx_qsy_allowed: 'Дозволити зміну частоти передачі під час передачі',
    tx_qsy_allowed_tip: 'Деякі трансивери не обробляють команди CAT під час передачі. Тобто в режимі рознесення частот цей параметр, можливо, доведеться вимкнути.',
    quick_call: 'Подвійний клік на позивному вмикає передачу', quick_call_tip: 'Режим автоматичної передачі.',
    clock_group: 'Годинник',
    clock_sync: 'Брати час із серверів часу (SNTP)',
    clock_sync_tip: 'FT8 і FT4 потребують годинника, що відстає від UTC чи поспішає не більше ніж на секунду. Програма питає сервери кожні 15 хвилин і веде за ними власний час: періоди, передачу, журнал. Годинника комп\'ютера вона не змінює, тож права адміністратора не потрібні.',
    time_servers: 'Сервери часу:',
    time_servers_tip: 'Імена серверів NTP, з :портом, якщо він не 123; кілька — через пропуск. Береться той, що відповів найшвидше.',
    clock_label: 'Годинник %1 с', clock_tip: 'UTC за %1: %2 с від годинника комп\'ютера',
    clock_asking: 'Годинник: питаю', clock_no_server: 'Годинник: немає сервера',
    tx_watchdog: 'Сторож передачі, хвилин:', watchdog_off: '0 — вимкнено',
    watchdog_label: 'WD:%1m', runaway: 'Сторож передачі спрацював',
    tune_watchdog: 'Сторож налаштування тоном, секунд:',
    audio: 'Звук', soundcard: 'Звукова карта', input: 'Вхід:', output: 'Вихід:', channel: 'Канал:',
    mono: 'Моно', left: 'Лівий', right: 'Правий', tx_level: 'Рівень передачі, дБ:',
    system_default: 'Системний',
    save_directory: 'Каталог збереження', location: 'Розташування:',
    radio: 'Трансивер', rig: 'Трансивер:', rig_none: 'Немає', cat_control: 'Керування CAT',
    host: 'Адреса:', port: 'Порт:', rig_mode_none: 'Не змінювати',
    split_operation: 'Рознесення частот', split_none: 'Немає',
    split_none_tip: 'Не використовувати рознесення (не рекомендовано).', split_rig: 'Трансивер',
    split_rig_tip: 'Використовувати для рознесення VFO A+B (працює з багатьма трансиверами, але задіює обидва VFO).',
    split_fake_it: 'Імітувати',
    split_fake_it_tip: 'Використовувати для рознесення лише VFO A (програма тимчасово змінює частоту трансивера під час передачі).',
    rig_data: 'Дані трансивера', pwr_and_swr: 'Зчитувати й показувати потужність і КСХ',
    pwr_and_swr_tip: 'Зчитувати й показувати потужність передачі та КСХ вашого трансивера. А також ALC, якщо трансивер її читає; чого він прочитати не може, того не показано.',
    halt_swr: 'Припиняти передачу, коли КСХ > 2,5', halt_swr_tip: 'Негайно припиняти передачу, коли КСХ перевищує 2,5.',
    poll_interval: 'Інтервал опитування:', poll_suffix: 'с',
    poll_interval_tip: 'Як часто опитувати трансивер про стан. Більший інтервал означає, що зміни в трансивері помічатимуться повільніше.',
    serial_port: 'Послідовний порт:', serial_port_tip: 'Послідовний порт для керування CAT.',
    network_server: 'Мережевий сервер:',
    network_server_tip: "Необов'язкові ім'я вузла й порт мережевої служби.\nЛишіть порожнім, щоб узяти розумне значення для цієї машини.\nФормати:\n\tвузол:порт\n\tIPv4-адреса:порт\n\t[IPv6-адреса]:порт",
    usb_device: 'Пристрій USB:',
    usb_device_tip: "Необов'язкове визначення пристрою.\nЛишіть порожнім, щоб узяти розумне значення для трансивера.\nФормат:\n\t[VID[:PID[:VENDOR[:PRODUCT]]]]",
    serial_port_parameters: 'Параметри послідовного порту', baud_rate: 'Швидкість:',
    baud_rate_tip: 'Швидкість послідовного порту; має збігатися з налаштуванням трансивера.',
    data_bits: 'Біти даних', data_bits_tip: "Кількість бітів даних для зв'язку з інтерфейсом CAT трансивера (зазвичай вісім).",
    default_value: 'За замовчуванням', seven: 'Сім', eight: 'Вісім',
    stop_bits: 'Стопові біти', stop_bits_tip: "Кількість стопових бітів для зв'язку з інтерфейсом CAT трансивера (подробиці шукайте в посібнику до трансивера).",
    one: 'Один', two: 'Два',
    handshake: 'Керування потоком', handshake_tip: "Протокол керування потоком між комп'ютером і інтерфейсом CAT трансивера (зазвичай «Немає», але деяким потрібне «Апаратне»).",
    handshake_none: 'Немає', hardware: 'Апаратне',
    force_control_lines: 'Примусові рівні ліній', force_control_lines_tip: 'Особливе керування лініями порту CAT.',
    high: 'Високий', low: 'Низький',
    test_cat: 'Перевірити CAT',
    test_cat_tip: "Спробувати з'єднатися з трансивером із цими налаштуваннями. Кнопка позеленіє в разі успіху або почервоніє, якщо є проблема.",
    test_ptt: 'Перевірити PTT',
    test_ptt_tip: 'Спробувати ввімкнути передавач.\nНатисніть ще раз, щоб вимкнути. Зазвичай потужності на виході\nбути не повинно, бо звук у цей момент не формується.\nПеревірте, що індикація передачі на трансивері та у вашому\nінтерфейсі поводиться як належить.',
    ptt_method: 'Спосіб керування передачею',
    vox_tip: 'Без окремого керування PTT: передавач вмикає власний VOX трансивера. Скористайтеся цим, якщо у вас немає апаратного інтерфейсу.',
    dtr_tip: 'Використовувати лінію DTR інтерфейсу RS-232 для вмикання передачі; потрібен апаратний інтерфейс. Так само працює частина промислових інтерфейсів. Можна взяти лінію DTR того самого порту, що й для CAT, або іншого порту.',
    cat_tip: 'Деякі трансивери вміють вмикати передачу командами CAT.\nСкористайтеся цим, якщо ваш трансивер таке підтримує\nі апаратного інтерфейсу для PTT немає.',
    rts_tip: 'Використовувати лінію RTS інтерфейсу RS-232 для вмикання передачі; потрібен апаратний інтерфейс. Так само працює частина промислових інтерфейсів. Можна взяти лінію RTS того самого порту, що й для CAT, або іншого. Зауважте: для порту CAT цей варіант недоступний, якщо ввімкнено апаратне керування потоком.',
    ptt_port_tip: 'Оберіть послідовний порт для керування передачею; цей параметр доступний, якщо вище обрано DTR або RTS. Це може бути той самий порт, що й для CAT.',
    the_cat_port: 'порт CAT',
    audio_source: 'Джерело звуку на передачу',
    audio_source_tip: 'Деякі трансивери вміють обирати звуковий вхід командою CAT.\nЦей параметр задає, який вхід буде використано\n(якщо він доступний, зазвичай найкращий варіант — Rear/Data).',
    hamlib_library: 'Бібліотека Hamlib:',
    hamlib_library_tip: 'Де лежить бібліотека Hamlib. Порожнє — та, яку поставило «Оновити Hamlib», а без неї та, що її тримає система; підійде й бібліотека WSJT-X (libhamlib-4.dll у теці bin на Windows).',
    hamlib_missing: 'Немає бібліотеки Hamlib (%1): лише Hamlib NET rigctl і VOX.',
    hamlib_missing_omnirig: 'Немає бібліотеки Hamlib (%1): лише Hamlib NET rigctl, OmniRig і VOX.',
    in_use: 'Використовується:',
    update_hamlib: 'Оновити Hamlib',
    update_hamlib_tip: 'Завантажити Hamlib %1, випуск, з яким цю програму перевірено, з випусків самого Hamlib і перевірити його за SHA256. Він діятиме після перезапуску програми, поки поле «Бібліотека Hamlib» порожнє; бібліотека, що використовується зараз, лишається на місці.',
    revert_update: 'Скасувати оновлення',
    revert_update_tip: 'Повернутися до бібліотеки, яку замінило оновлення, після перезапуску програми.',
    backed_up: 'Резервна копія:',
    backed_up_none: 'немає',
    downloading: 'Завантаження…',
    after_restart: 'Діятиме після перезапуску програми.',
    colors: 'Кольори', decode_highlighting: 'Виділення декодів',
    kind_cq: 'CQ у повідомленні', kind_my_call: 'Мій позивний у повідомленні', kind_tx: 'Передане повідомлення',
    kind_dxcc: 'Нова країна', kind_dxcc_band: 'Нова країна на діапазоні',
    kind_grid: 'Новий локатор', kind_grid_band: 'Новий локатор на діапазоні',
    kind_call: 'Новий позивний', kind_call_band: 'Новий позивний на діапазоні',
    kind_continent: 'Новий континент', kind_continent_band: 'Новий континент на діапазоні',
    kind_cq_zone: 'Нова зона CQ', kind_cq_zone_band: 'Нова зона CQ на діапазоні',
    kind_itu_zone: 'Нова зона ITU', kind_itu_zone_band: 'Нова зона ITU на діапазоні',
    fg_unset: 'колір тексту не задано', bg_unset: 'колір тла не задано',
    highlighting_tip: 'Вмикайте й вимикайте прапорцями; правий клік на рядку змінює або скидає колір тексту чи тла та повертає типові значення. Перетягуванням змінюється пріоритет.',
    foreground_color: 'Колір тексту ...', unset_foreground: 'Скасувати колір тексту',
    background_color: 'Колір тла ...', unset_background: 'Скасувати колір тла',
    reset_item: 'Повернути типові значення',
    reset_1: 'Типове виділення 1', reset_2: 'Типове виділення 2',
    reset_tip: 'Натисніть, щоб повернути всім видам виділення типові кольори та пріоритети.',
    rescan_log: 'Перечитати журнал ADIF', rescan_log_tip: 'Натисніть, щоб ще раз переглянути журнал ADIF і оновити відомості про попередні зв\'язки.',
    by_mode: 'Виділяти за режимом', by_mode_tip: 'Позначте, щоб нові країни, локатори та позивні визначалися окремо для кожного режиму.',
    only_fields: 'Лише потрібні поля локатора', only_fields_tip: 'Позначте, щоб виділення локаторів діяло лише для неопрацьованих полів',
    wae: 'Враховувати додаткові суб\'єкти WAE', also_73: 'Виділяти також повідомлення з 73 або RR73',
    highlight_orange: 'Виділяти помаранчевим:', highlight_blue: 'Виділяти синім:',
    highlight_orange_tip: 'Виділяти позивні чи локатори помаранчевим тлом. Позивні й локатори розділяйте комою, і після кожного позивного має стояти кома.\nПрефікс із двох чи трьох знаків закінчується крапкою з комою (SP;), а ціль CQ стоїть між комами (,EU,).',
    highlight_blue_tip: 'Виділяти позивні чи локатори синім тлом. Позивні й локатори розділяйте комою, і після кожного позивного має стояти кома.\nПрефікс із двох чи трьох знаків закінчується крапкою з комою (SP;), а ціль CQ стоїть між комами (,EU,).',
    advanced: 'Додатково', decoding: 'Декодування', depth: 'Швидка фаза:', preset: 'Фонова фаза:',
    fast: 'Швидкий', normal: 'Звичайний', deep: 'Глибокий',
    economy: 'Економний', recommended: 'Рекомендований', maximum: 'Максимальний',
    band_from: 'Від, Гц:', band_to: 'До, Гц:',
    reporting: 'Звітування', network_services: 'Мережеві служби',
    psk: 'Надсилати споти на PSK Reporter', antenna: 'Антена:',
    udp_group: 'Сервер UDP', udp_server: 'Сервер UDP:', udp_port: 'Номер порту сервера UDP:',
    accept_udp: 'Приймати запити UDP',
    secondary_udp: 'Другий сервер UDP', adif_broadcast_enabled: 'Розсилати ADIF записаних зв\'язків',
    server_name: 'Ім\'я або IP-адреса сервера:', server_port: 'Номер порту сервера:',
    web_group: 'Веб-інтерфейс', web_lan: 'Відкрити цю сторінку для локальної мережі',
    web_lan_hint: 'Адресу для інших пристроїв тоді покаже рядок стану. Хто відкрив сторінку, той керує станцією, і передачею теж.',
    web_lan_tip: 'Вимкнено: сторінку видно лише на цій машині. Увімкнено: ще й на машинах локальної мережі, за адресою цієї машини й тим самим портом. Якщо програму запущено з --listen, вона слухає названу там адресу, і цей прапорець нічого не міняє. Віконна збірка віддає сторінку лише тоді, коли прапорець увімкнено.',
    web_names: 'Імена в мережі:',
    web_names_tip: 'Імена, за якими сторінку відкривають, крім адреси цієї машини, як-от дане їй проксі мережі (ft.lan); кілька — через пропуск. Іменем, якого тут немає, сторінка не відкриється: так сайт з інтернету не дістанеться станції власним іменем.',
    filter_tab: 'Фільтр країн', country_filter_group: 'Фільтр країн',
    filter_exclude: 'Виключення: ховати виключені країни й не працювати з ними',
    filter_hunt: 'Лише потрібні: показувати тільки потрібні країни',
    filter_continents: 'Лише континенти:',
    continents: ['Африка', 'Антарктида', 'Азія', 'Європа', 'Пн. Америка', 'Океанія', 'Пд. Америка'],
    filter_explained: 'Вирішує за країною DXCC, а не за збігом тексту. Країна може бути лише в одному списку. Виключена країна не з\'являється ні в активності на діапазоні, ні у вікні частоти прийому, не передається іншим програмам по UDP, і зв\'язок із нею неможливий: автопослідовність не відповість їй, хай що вона передає, її позивний не приймається в «Позивний DX», і жодне повідомлення до неї не йде в ефір. Її станції виключено, хоч би звідки вони працювали, за домашнім позивним: якщо виключено США, то й DL/K1ABC у Німеччині та K1ABC/MM на морі. «Лише потрібні» показує тільки потрібні країни й має пріоритет: якщо його вимкнути, виключення ховають те саме, що й раніше. «Лише потрібні» й континенти тільки ховають і дивляться, звідки станція працює: автопослідовність не починає зв\'язок зі станцією, яку вони ховають, розпочатий зв\'язок триває, а викликати таку станцію вручну можна. Вони ховають і декод, країну якого визначити не вдалося — довільний текст, нерозгаданий позивний <...>.',
    find_country: 'Почніть вводити назву країни…',
    show_all: 'Усі', show_excluded: 'Виключені: %1', show_wanted: 'Потрібні: %1',
    untick_shown: 'Зняти позначки з показаних',
    col_exclude: 'Виключити', col_hunt: 'Потрібна', col_country: 'Країна',
    exclude_country: 'Виключити: %1', hunt_country: 'Потрібна: %1',
    not_in_cty: '%1 — немає в cty.dat',
    no_cty: 'Файлу cty.dat немає, тож позначати нічого, і фільтр не відрізнить одну країну від іншої.',
    hunt_empty: '«Лише потрібні» нічого не робить, доки не позначено жодної потрібної країни.',
    quick_exclude: 'Виключення (%1)',
    quick_exclude_tip: 'Ховати виключені країни й не працювати з ними. Списки — у налаштуваннях, вкладка «Фільтр країн».',
    quick_hunt: 'Лише потрібні (%1)',
    quick_hunt_tip: 'Показувати тільки потрібні країни. Якщо вимкнути, виключення лишаються як були.',
    quick_continents: 'Континенти:',
    quick_continents_tip: 'Показувати лише натиснуті континенти; якщо не натиснуто жодного — усі.',
    site_tab: 'Сайт дипломів', callbook_tab: 'Довідник', automation_tab: 'Автоматизація', site_enabled: 'Надсилати записані QSO на uahamaward.com',
    websocket_port: 'Порт WebSocket:',
    language_tab: 'Мова', language: 'Мова інтерфейсу:',
    off: 'вимкнено',
    qrz_user: 'Користувач QRZ.com:', password: 'Пароль:',
    config_dir: 'Налаштування, журнал і cty.dat — у %1',
    receiving: 'Прийом', playback: 'Відтворення записів', monitor_off: 'Не слухає',
    tx_status: 'Передача: %1', last_tx: 'Остання передача: %1', simulated: '(запис: в ефір нічого не йде)',
    rig_none_status: 'Трансивер: немає', rig_connected: 'Трансивер: %1 МГц',
    rig_off: 'Трансивер: немає зв’язку',
    clipping: 'зрізання %1 %',
    filter_status: 'Фільтр: %1 (приховано %2)',
    status_hunting: 'лише потрібні %1', status_excluding: 'виключено %1',
    site_connected: 'UaHam: підключено, надіслано %1', site_waiting: 'UaHam: очікує на порту %1', site_unsent: ', ще не надіслано %1',
    connected_on_port: 'підключено на порту %1', waiting_on_port: 'очікує на браузер на порту %1',
    site_error: 'помилка: %1',
    add_qrz: 'Додайте обліковий запис QRZ.com у Налаштування → Довідник, щоб бачити, хто це.',
    open_qrz: 'Відкрити на qrz.com', qrz_failed: 'QRZ.com: %1',
    logged: 'QSO з %1 записано в журнал', logged_simulated: 'QSO з %1 завершено (запис: у журнал не йде)',
    playback_done: 'Записи відтворено',
    new_entity: 'нова країна', new_square: 'новий квадрат', worked_before: 'уже працювали',
    cq_elsewhere: 'CQ не для нас', background_wave: 'знайдено після дедлайну відповіді',
    low_confidence: 'знайдено з частиною, узятою як відома, і з сигналом збігається слабо',
    doubt_square: 'квадрат не в країні позивного: найімовірніше, цього ніхто не передавав',
    doubt_no_country: 'жодна країна не має такого позивного: найімовірніше, цього ніхто не передавав',
    doubt_hash_square: 'квадрат від позивного, почутого лише хешем: найімовірніше, цього ніхто не передавав',
    doubt_rover: 'ровер (/R) працює в УКХ-контестах, а не на цьому діапазоні: найімовірніше, цього ніхто не передавав',
    doubt_free_text: 'вільний текст на тринадцять знаків без пропуску: найімовірніше, цього ніхто не передавав',
    doubt_telemetry: 'телеметрія, яку в ефірі майже не передають: найімовірніше, цього ніхто не передавав',
    doubt_contest: 'обмін контесту від позивного, якого більше ніде не чути: поза контестом найімовірніше цього ніхто не передавав',
    doubt_hash_fox: 'повідомлення DXpedition від Fox, почутого лише хешем: найімовірніше, цього ніхто не передавав',
    set_call: 'Вкажіть свій позивний і локатор у Налаштуваннях.',
  },
  es: {
    offline: 'Sin conexión con el programa. Reintentando…',
    mode: 'Modo', band: 'Banda', mhz: 'MHz', hz: 'Hz',
    open_recordings: 'Abrir grabaciones…', settings: 'Ajustes',
    select: 'Seleccionar', select_tip: 'Elegir entre las carpetas del equipo donde funciona el programa.',
    up: 'Subir', up_tip: 'La carpeta que contiene esta', places: 'Lugares', look_in: 'Buscar en:',
    file: 'Archivo', view_menu: 'Ver', decode_menu: 'Decodificar', settings_menu: 'Ajustes…',
    delete_saved: 'Borrar todos los archivos *.wav y *.c2 guardados', confirm_delete: 'Confirmar borrado',
    delete_saved_ask: '¿Seguro que desea borrar todos los archivos *.wav y *.c2 de "%1"?',
    delete_saved_note: 'Solo se borran las grabaciones hechas por "Guardar": los demás archivos se quedan.',
    yes: 'Sí', no: 'No',
    enable_ap: 'Habilitar AP',
    wide_graph: 'Cascada', wide_graph_tip: 'Muestra la cascada',
    dark_style: 'Utilizar Modo Oscuro',
    agcc: 'AGCc',
    agcc_tip: 'Compensación del AGC: iguala la ganancia del receptor al comienzo de cada periodo. Para un receptor con el AGC activado.',
    save_menu: 'Guardar', save_none: 'Ninguno', save_decoded: 'Guardar lo decodificado', save_all: 'Guardar todo',
    remove_after_30_days: 'Eliminar archivos guardados después de 30 días',
    all_txt_one: 'No dividir ALL.TXT', all_txt_yearly: 'Dividir ALL.TXT anualmente',
    all_txt_monthly: 'Dividir ALL.TXT mensualmente', all_txt_off: 'Deshabilitar la escritura en ALL.TXT',
    help_menu: 'Ayuda', about: 'Acerca de FT Station', author_role: 'Ingeniero de software',
    disclaimer: 'FT Station se ofrece sin ninguna garantía. Se usa bajo su propia responsabilidad: el autor no responde de ningún daño que su uso pueda causar.',
    band_activity: 'Actividad en la banda', rx_frequency: 'Frecuencia RX', number: '#', message: 'Mensaje',
    controls: 'Controles', start: 'Inicio', start_tip: 'Frecuencia en el borde izquierdo de la cascada',
    bins_per_pixel: 'Bins/Pixel', bins_per_pixel_tip: 'Factor de compresión de la escala de frecuencia',
    n_avg: 'N Avg', n_avg_tip: 'Número de FFT promediadas (controla la velocidad de la cascada)',
    palette: 'Paleta', palette_tip: 'Seleccionar la paleta de la cascada',
    flatten: 'Aplanar', flatten_tip: 'Aplana la línea base del espectro en la banda decodificada.',
    gain: 'Ganancia', gain_tip: 'Ganancia de la cascada', zero: 'Cero', zero_tip: 'Cero de la cascada',
    time_stamp: 'Fecha/hora', time_stamp_tip: 'Posición de la hora sobre cada línea de intervalo',
    stamp_off: 'Apagado', stamp_left: 'Izquierdo', stamp_right: 'Derecho', wf_bars: 'Barras', wf_freq: 'Frec',
    spec_current: 'Actual', spec_cumulative: 'Acumulativo', spec_linear_avg: 'Prom. lineal', spec_tip: 'Seleccionar datos para visualización espectral',
    smooth: 'Suavizar', smooth_tip: 'Suavizado del espectro de promedio lineal',
    spec_percent: 'Espec', spec_percent_tip: 'Fija la parte de la ventana que ocupa el espectro.',
    spec_gain: 'Ganancia del espectro', spec_zero: 'Cero del espectro',
    log_qso: 'Guardar QSO',
    log_qso_tip: 'Escribe un QSO en el log: la ventana muestra lo que se anotará y Aceptar lo escribe.',
    monitor: 'Monitor', erase: 'Borrar', enable_tx: 'Activar TX', halt_tx: 'Detener TX',
    stop: 'Detener', stop_tip: 'Dejar de escuchar o de reproducir las grabaciones.',
    tune: 'TX Tono', tune_tip: 'Activar/Desactivar TX con tono continuo', seconds_left: '%1 s',
    pwr: 'Pwr', pwr_tip: 'Ganancia digital de transmisión %1 dB',
    erase_tip: 'Borra la ventana derecha. Doble clic para borrar ambas ventanas.',
    decode: 'Decodificar', decode_tip: 'Decodificar el último periodo de RX en la frecuencia del QSO',
    auto_cq: 'Auto CQ', auto_call: 'Auto llamada', auto_queue: 'Auto cola',
    dx_call: 'Indicativo DX', dx_grid: 'Locator DX', reports: 'Reportes', sent_rcvd: 'env. %1, rec. %2',
    bearing: 'Az: %1   %2 km',
    lookup_tip: 'Buscar el indicativo en la base de datos.\nClic derecho: buscar el indicativo en QRZ.com.',
    add_tip: 'Añadir indicativo y locator a la base de datos.\nClic derecho: buscar el indicativo en hamqth.com.',
    add_to_call3: 'Añadir a CALL3.TXT', call3_replace: '%1\nya está en CALL3.TXT, ¿desea reemplazarlo?',
    dx_call_tip: 'Indicativo de la estación a trabajar', dx_grid_tip: 'Locator de la estación a trabajar',
    report: 'Reporte', db: 'dB',
    report_tip: 'Reporte de señal: relación señal/ruido en un ancho de banda de referencia de 2500 Hz (dB).',
    meter_power: 'Pwr', meter_power_tip: 'Potencia de salida según el equipo, respecto a su potencia máxima.',
    meter_swr: 'ROE', meter_swr_tip: 'ROE según el equipo: amarillo por encima de 1,5, rojo por encima de 2.',
    meter_alc: 'ALC',
    meter_alc_tip: 'ALC según el equipo; en FT8 conviene que no actúe. La escala es la del equipo: de 0 a 1 en la mayoría, de 0 a 5 en el TS-480.',
    callers: 'Llamantes', next_caller: 'Siguiente llamante', next_caller_tip: 'Responder a la primera estación que espera en la cola',
    caller_tip: 'Doble clic: responder a esta estación',
    caller_calling: 'llamando', caller_working: 'en QSO', caller_postponed: 'aplazado',
    caller_back: 'ha vuelto', caller_back_roger: 'ha vuelto, necesita RR73', caller_logged: 'registrado', caller_gone: 'se fue', caller_gone_tried: 'se fue, sin respuesta',
    pounce: 'Al acecho',
    cq_only: 'Solo CQ', cq_only_tip: 'Solo mensajes CQ.',
    cq_73: 'CQ/73', cq_73_tip: 'Solo mensajes CQ o 73.',
    pounce_tip: 'Con esta opción y un indicativo en el campo Indicativo DX, se llama a la estación en cuanto se la oye llamar CQ o enviar 73. Activar TX debe estar encendido: hasta entonces no sale nada.',
    hold_tx: 'Mantener Frec. TX', tx_first: 'Tx par/1ro',
    hound_button_tip: 'Activar o desactivar el modo Hound de FT8.',
    rx_all_freqs: 'RX en todas las frecuencias', rx_all_freqs_tip: 'Decodificar a otros Hound que llaman por encima de 1000 Hz de audio',
    hound: 'Hound', hound_tip: 'Modo DXpedición de FT8: operador Hound que llama al DX.',
    hound_watchdog_label: 'HWD:%1m', special_activity: 'Actividad operativa especial',
    call_info: 'Datos de llamada',
    heard_by_tab: 'Me oyen', heard_by_ask: 'Preguntar a PSK Reporter',
    heard_by_ask_tip: 'Cada cinco minutos mientras transmite, y hasta diez minutos después, pregunta a pskreporter.info quién ha oído su indicativo. Solo se envía su indicativo. Las estaciones que le responden en el aire aparecen aquí sin ello.',
    heard_by_setting: 'Preguntar a PSK Reporter quién me oye (pestaña "Me oyen")', heard_by_asked: 'consultado a las %1 UTC',
    heard_by_none: 'Nadie en la última media hora. Aquí aparecen las estaciones que le responden en el aire y, con la casilla marcada, los informes de PSK Reporter sobre usted.',
    heard_by_summary: 'Estaciones: %1, países: %2 en los últimos 30 minutos', heard_by_farthest: '; la más lejana %1, %2 km',
    heard_balance: 'Le oyen a %1 dB respecto a cómo los oye usted (mediana; estaciones: %2)',
    heard_weak: 'Le oyen %1 dB peor que usted a ellos (mediana; estaciones: %2). Si su potencia es parecida a la de ellos, compruebe el nivel de audio y el ALC, la antena y la ROE.',
    heard_by_columns: 'UTC|Indicativo|País|Locator|km|dB|Banda|TX Hz|Vía', heard_by_air: 'en el aire',
    ignore_tab: 'Ignorar', ignored_stations: 'Estaciones ignoradas',
    ignored_tip: 'Un indicativo de esta lista, puesto por Ignorar auto. o a mano, no aparece en Actividad en la banda salvo que le llame, y el autómata ni le responde ni le llama. Un indicativo por línea.',
    auto_ignore: 'Ignorar auto.',
    auto_ignore_tip: 'Si el temporizador de TX se agota mientras Auto llamada llama a una estación, esta se añade a la lista de ignorados.',
    add_station: 'Agregar estación', add_station_tip: 'Añadir el Indicativo DX actual a la lista de estaciones ignoradas.',
    add_to_perm_ignore: 'Ignorar siempre',
    add_to_perm_ignore_tip: 'Añadir la lista actual de ignorados a la permanente de los ajustes (solo añade, nunca quita).',
    clear: 'Borrar', clear_ignore_tip: 'Vaciar la lista de estaciones ignoradas: vuelve a contener solo la permanente.',
    ignore_station: 'Ignorar estación', ignore_station_tip: 'Añadir la estación a la lista temporal de ignorados.',
    others_tab: 'Otros', mode_switching: 'Cambio de modo', smart_mode_switching: 'Cambio de modo inteligente',
    mode_switching_smart_tip: 'Auto llamada durante tantos periodos sin nadie a quien llamar, luego Auto CQ durante tantos CQ sin respuesta, y vuelta a empezar.\n\nClic izquierdo: activa o desactiva el cambio de modo.\nClic derecho: activa el cambio de modo inteligente.\nEl modo inteligente desactiva Mantener Frec. TX durante el ciclo de Auto llamada y busca una frecuencia libre antes del primer Auto CQ.',
    mode_now: 'Cambiar ya', mode_now_tip: 'Pasar inmediatamente de Auto CQ a Auto llamada.',
    free_freq_auto: 'Auto', free_freq_tip: 'Fija automáticamente la frecuencia de TX analizando la actividad de la banda.',
    free_freq_after: 'Buscar frec. libre tras cambio auto. de banda/modo', free_freq_wide: 'Ancho (200-3000)', free_freq_narrow: 'Estrecho (500-2000)',
    free_freq_follow: 'Mantener la TX en una frecuencia tranquila', free_freq_follow_tip: 'Con la TX activada y sin QSO en curso, mueve la frecuencia de TX al lugar más tranquilo de su medio minuto en la cascada cuando la suya suena 10 dB más fuerte. No con "Mantener Frec. TX". "Auto" también mira la cascada de ese medio minuto.',
    free_freq_hint: 'Un clic elige una vez, ahora, y la barra de estado dice qué y por qué. El clic derecho activa o desactiva "Mantener la TX en una frecuencia tranquila": el botón está verde mientras está activo y, con la TX activada y sin QSO en curso, la frecuencia de TX se mueve sola cuando su lugar suena 10 dB más fuerte que el más tranquilo.',
    free_moved_waterfall: '%1: TX de %2 a %3 Hz, el lugar más tranquilo de la cascada en su medio minuto',
    free_stays_waterfall: '%1: la TX sigue en %2 Hz, en su medio minuto de la cascada no hay un lugar claramente más tranquilo',
    free_moved_decodes: '%1: TX de %2 a %3 Hz, lejos de los decodificados (su medio minuto aún no se ha oído)',
    free_stays_decodes: '%1: la TX sigue en %2 Hz, sin decodificados cerca (su medio minuto aún no se ha oído)',
    free_none: '%1: no hay frecuencia de TX libre entre %2 y %3 Hz',
    filtering: 'Filtrado',
    filtering_tip: 'Deja fuera de Actividad en la banda y de Auto llamada las estaciones que filtran las pestañas Filtrado y Prefijos y la Señal mín. de la pestaña Otros. Siempre se muestran la estación que nos llama y la que está en QSO.',
    alerts_tab: 'Alertas', enable_alerts: 'Activar alertas de audio',
    enable_alerts_tip: 'Activa o desactiva las alertas de audio. Suenan en el dispositivo de audio predeterminado, pero no mientras la salida del equipo sea ese dispositivo.',
    audio_alerts: 'Alertas de audio',
    alert_continent: 'Nuevo continente', alert_continent_band: 'Nuevo continente en banda', alert_dxcc: 'Nuevo DXCC', alert_dxcc_band: 'Nuevo DXCC en banda',
    alert_cq_zone: 'Nueva zona CQ', alert_cq_zone_band: 'Nueva zona CQ en banda', alert_itu_zone: 'Nueva zona ITU', alert_itu_zone_band: 'Nueva zona ITU en banda',
    alert_grid: 'Nuevo locator', alert_grid_band: 'Nuevo locator en banda', alert_my_call: 'Mi indicativo',
    alert_wanted: 'Indicativos, locators, prefijos y llamadas dirigidas buscados', alert_dx_call: 'Indicativo DX o Locator DX en el mensaje', alert_cq: 'CQ en el mensaje',
    alert_wanted_tip: 'Indicativos, locators, prefijos y llamadas dirigidas buscados. Esta categoría usa las entradas de "Resaltar en naranja" y "Resaltar en azul".',
    test_alerts: 'Probar', test_alerts_tip: 'Probar los sonidos de alerta.',
    alert_note_1: 'Las alertas suenan en el dispositivo de audio predeterminado (normalmente los altavoces del PC).',
    alert_note_2: 'Asegúrese de que el equipo NO está conectado por el dispositivo predeterminado: ft-station no las reproduce en el dispositivo de salida del equipo.',
    alert_note_3: 'Haga ajustes adecuados en la pestaña Colores para ver qué mensaje activó la alerta.',
    alert_note_4: '"Indicativos, locators, prefijos y llamadas dirigidas buscados" usa las entradas de "Resaltar en naranja" y "Resaltar en azul".',
    alert_note_page: 'Esta página también las reproduce mientras esté abierta en otro ordenador que el del programa.',
    new_alerts_tip: 'Si una estación que llama CQ coincide con la selección, sonará una alerta y sus datos se añadirán al registro de alertas.',
    custom_alerts: 'Alertas personalizadas',
    custom_alerts_tip: 'Aquí puede definir criterios propios para las alertas.\nLos textos separados por comas se comparan con las estaciones que llaman CQ.\nPueden ser prefijos, sufijos o indicativos completos.\nEjemplo: SP,SQ,HF,SQ9FVE,FVE',
    alerts_log: 'Registro de alertas', alerts_log_tip: 'Aquí se muestra todo el historial de alertas.',
    prefixes_tab: 'Prefijos', new_on_band: 'Nuevo en banda', new_any: 'Nuevo',
    new_on_band_tip: 'En Actividad en la banda solo se mostrarán estaciones con Indicativo/DXCC/Continente... nuevos en la banda',
    new_any_tip: 'En Actividad en la banda solo se mostrarán estaciones con Indicativo/DXCC/Continente... nuevos',
    news_call: 'Indicativo', news_dxcc: 'DXCC', news_continent: 'Continente', news_grid: 'Locator', news_cq_zone: 'Zona CQ', news_itu_zone: 'Zona ITU',
    min_signal: 'Señal mín.', min_signal_tip: 'Mostrar solo estaciones con señal más fuerte que... Con -30 está desactivado.',
    prefix_filter: 'Filtro de prefijos:',
    prefix_filter_tip: 'Controla el filtrado por prefijos\n- Apagado: sin filtrado\n- Excluir: excluir los prefijos de la lista\n- Incluir: incluir solo los prefijos de la lista',
    mode_off: 'Apagado', mode_include: 'Incluir', mode_exclude: 'Excluir', mode_show_only: 'Mostrar solo', mode_prefer: 'Preferir',
    prefix_lines: 'Prefijos por banda:',
    prefix_lines_tip: "Lista de prefijos y entidades DXCC que se incluyen o excluyen de Actividad en la banda.\nAdmite prefijos o nombres DXCC en inglés (precedidos de '+').\nCada línea contiene las entradas de una banda.\nEjemplo:\n80m:SP,GB,DE\n40m:+poland,+england,+germany",
    cq_dx_from: 'Ignorar CQ DX de:', cq_dx_from_tip: 'Con esta opción se ignoran las estaciones de su continente que llaman CQ DX.',
    cq_targets: 'Destinos de CQ',
    cq_targets_tip: 'Aquí puede incluir o excluir destinos de CQ concretos, p. ej. CQ EU, CQ SP, etc.\nCon "Mostrar solo" se muestran únicamente las estaciones con un destino de CQ de la lista.\nCon "Preferir", los destinos de la lista tienen prioridad sobre los demás.',
    cq_target_list_tip: 'Lista de destinos de CQ separados por comas.\nEjemplo: NA,AS,JA,TEST,VK',
    filter_callers: 'Aplicar el filtrado a las estaciones que nos llaman',
    filter_callers_tip: 'Al llamar CQ, comprueba si la estación que responde pasa nuestro filtrado.\nSi no, el programa no le responde automáticamente.',
    auto_call_turn: 'Auto llamada #', auto_cq_turn: 'Auto CQ #',
    alternate: 'Auto CQ alterna par/impar',
    alternate_tip: 'Con el cambio de modo activado, alterna la TX par/impar al comienzo de cada ciclo de Auto CQ.',
    treat_73: 'Tratar los 73 como CQ',
    treat_73_tip: 'Con "Solo CQ" activado, incluye las estaciones que envían 73/RR73. Auto llamada las llama como si fueran CQ.',
    priority: 'Prioridad:',
    priority_tip: 'A quién llama primero Auto llamada. Primero país nuevo: un país nuevo, luego una cuadrícula nueva, luego la más lejana, luego la más fuerte. Último decodificado: la última estación decodificada. Intensidad de señal: la más fuerte. Distancia: la más lejana.',
    new_country_first: 'Primero país nuevo', last_decoded: 'Último decodificado',
    strongest: 'Intensidad de señal', farthest: 'Distancia',
    mode_switch_label: 'MS %1/%2',
    ignore_list: 'Lista de ignorados', permanent_ignore: 'Lista permanente de ignorados:',
    permanent_ignore_tip: 'Estos indicativos pasan a la lista de ignorados al iniciar, con «Borrar» y en cuanto se añaden aquí.',
    reset_interval: 'Intervalo de reinicio de la lista, minutos:',
    generate: 'Genera Mensajes Estándar', generate_tip: 'Generar los mensajes estándar para un QSO mínimo',
    next: 'Siguiente', next_tip: 'Poner en cola el siguiente mensaje de TX', next_tx: 'Siguiente %1',
    send_next_tip: 'Enviar este mensaje en el siguiente intervalo de TX',
    now: 'Ahora', now_tip: 'Cambiar a este mensaje de TX AHORA',
    free_text_tip: 'Escriba un mensaje de texto libre (máximo 13 caracteres)\no elija una macro de la lista desplegable.\nPulse INTRO para añadir el texto actual a la lista\nde macros. La lista se edita en Ajustes (F2).',
    tx1_double_tip: 'Doble clic para usar o no el mensaje Tx1 al comenzar un QSO con una estación',
    tx4_double_tip: 'Doble clic para alternar entre los mensajes RRR y RR73 en Tx4\nRR73 solo debe usarse cuando se confía en que no hará falta repetir mensajes',
    tx5_double_tip: 'Doble clic para volver al mensaje 73 estándar',
    tx5_right_tip: 'Clic derecho para conservar el texto libre de Tx5',
    tx_macros: 'Macros TX', tx_macros_tip: 'Ajuste de mensajes de texto libre', new_macro: 'Nueva macro',
    tx5_macros: 'Macros de Tx5',
    add: 'Agregar', delete: 'Borrar',
    country_filter: 'Filtro de países:', decodes_hidden: 'Decodificados ocultos:',
    qsos_sent: 'QSO enviados:', reset_counters: 'Reiniciar contadores', lookup: 'Buscar', qrz_lookup: 'Buscar en QRZ.com',
    open_hint: 'Una carpeta de archivos de «Guardar todo» de WSJT-X, o un archivo .wav, en el equipo donde funciona el programa.',
    realtime: 'Al ritmo del aire, con cascada y todo',
    cancel: 'Cancelar', play: 'Reproducir', ok: 'Aceptar',
    log_confirm: 'Pulse Aceptar para confirmar el siguiente QSO:',
    log_call: 'Indicativo', log_start: 'Inicio', log_end: 'Fin',
    log_time_tip: 'UTC: día/mes/año horas:minutos:segundos',
    log_freq_tip: 'La frecuencia en que se transmitió, MHz',
    rpt_sent: 'Rpt. Enviado', rpt_rcvd: 'Rpt. Recibido', log_grid: 'Locator', log_name: 'Nombre',
    tx_power: 'Potencia TX', retain: 'Conservar', comments: 'Comentarios', log_pick: 'QSO',
    log_no_call: 'Advertencia: el campo Indicativo DX está vacío.',
    log_bad_time: '%1: día/mes/año horas:minutos:segundos, UTC.',
    log_bad_freq: 'Banda: la frecuencia en que se transmitió, en MHz.',
    log_bad_grid: 'Locator: cuatro o seis caracteres, o ninguno.',
    log_logged: '%1 ya está en el log: Aceptar escribe el QSO otra vez.',
    log_logged_waiting: '%1 ya está en el log y se enviará al sitio en cuanto se conecte su página: Aceptar escribe el QSO otra vez.',
    log_complete: 'El intercambio está completo: ambos reportes han pasado.',
    log_no_report: 'El intercambio no está completo: su reporte no ha llegado.',
    log_not_sent: 'El intercambio no está completo: nuestro reporte no ha salido.',
    log_not_acked: 'El intercambio no está completo: no han confirmado nuestro reporte.',
    log_not_rogered: 'El intercambio no está completo: no hemos confirmado su reporte.',
    general: 'General', station_details: 'Detalles de la estación', my_call: 'Mi Indicativo:', my_grid: 'Mi Locator:',
    display: 'Visualización', blank_line: 'Línea en blanco entre periodos de decodificación',
    blank_line_tip: 'Incluir una línea de separación entre periodos en Actividad en la banda.',
    blank_line_time: 'Línea en blanco con hora',
    blank_line_time_tip: 'Mostrar la línea de separación entre periodos con la hora del periodo.',
    principal_prefix: 'Mostrar el prefijo principal en vez del nombre del país',
    behavior: 'Comportamiento', rr73: 'RR73 en lugar de RRR',
    tx_qsy_allowed: 'Permitir cambios de frecuencia de TX mientras se transmite',
    tx_qsy_allowed_tip: 'Algunos equipos no pueden procesar comandos CAT mientras transmiten. Esto significa que si está operando en modo "split", puede que tenga que desmarcar esta opción.',
    quick_call: 'Doble clic en un indicativo activa la TX', quick_call_tip: 'Modo de transmisión automática.',
    clock_group: 'Reloj',
    clock_sync: 'Tomar la hora de servidores de tiempo (SNTP)',
    clock_sync_tip: 'FT8 y FT4 necesitan el reloj a menos de un segundo de UTC. El programa pregunta a los servidores cada 15 minutos y lleva con ellos su propia hora: los periodos, la transmisión, el log. El reloj del ordenador no se toca, así que no hacen falta permisos de administrador.',
    time_servers: 'Servidores de tiempo:',
    time_servers_tip: 'Nombres de servidores NTP, con :puerto si no es el 123; varios se separan con espacios. Se toma el que responde más rápido.',
    clock_label: 'Reloj %1 s', clock_tip: 'UTC según %1: %2 s respecto al reloj del ordenador',
    clock_asking: 'Reloj: consultando', clock_no_server: 'Reloj: sin servidor',
    tx_watchdog: 'Temporizador de TX, minutos:', watchdog_off: '0: desactivado',
    watchdog_label: 'WD:%1m', runaway: 'Temporizador de TX agotado',
    tune_watchdog: 'Temporizador de tono, segundos:',
    audio: 'Audio', soundcard: 'Tarjeta de Sonido', input: 'Entrada:', output: 'Salida:', channel: 'Canal:',
    mono: 'Mono', left: 'Izquierdo', right: 'Derecho', tx_level: 'Nivel de TX, dB:',
    system_default: 'Predeterminado del sistema',
    save_directory: 'Directorio de guardado', location: 'Ubicación:',
    radio: 'Radio', rig: 'Equipo:', rig_none: 'Ninguno', cat_control: 'Control CAT',
    host: 'Host:', port: 'Puerto:', rig_mode_none: 'Dejar como está',
    split_operation: 'Operación en split', split_none: 'Ninguno', split_none_tip: 'No usar split (no recomendado).',
    split_rig: 'Equipo', split_rig_tip: 'Usar VFO A+B para el split (funciona con muchos equipos, pero ocupa ambos VFO).',
    split_fake_it: 'Simulado',
    split_fake_it_tip: 'Usar solo el VFO A para el split (el programa cambia temporalmente la frecuencia del equipo durante la transmisión).',
    rig_data: 'Datos del equipo', pwr_and_swr: 'Leer y mostrar PWR y ROE',
    pwr_and_swr_tip: 'Leer y mostrar la potencia y la ROE del equipo al transmitir. También el ALC, si el equipo lo lee; lo que no puede leer no se muestra.',
    halt_swr: 'Detener TX si ROE > 2,5', halt_swr_tip: 'Dejar de transmitir de inmediato cuando la ROE supera 2,5.',
    poll_interval: 'Intervalo de sondeo:', poll_suffix: 's',
    poll_interval_tip: 'Intervalo de sondeo del equipo. Con intervalos más largos, los cambios en el equipo tardan más en detectarse.',
    serial_port: 'Puerto Serie:', serial_port_tip: 'Puerto serie utilizado para el control CAT.',
    network_server: 'Servidor de red:',
    network_server_tip: 'Nombre de host y puerto opcionales del servicio de red.\nDéjelo vacío para usar un valor razonable en este equipo.\nFormatos:\n\thost:puerto\n\tdirección-IPv4:puerto\n\t[dirección-IPv6]:puerto',
    usb_device: 'Dispositivo USB:',
    usb_device_tip: 'Identificación opcional del dispositivo.\nDéjelo vacío para usar un valor razonable para el equipo.\nFormato:\n\t[VID[:PID[:VENDOR[:PRODUCT]]]]',
    serial_port_parameters: 'Parámetros del puerto serie', baud_rate: 'Velocidad de transmisión:',
    baud_rate_tip: 'Velocidad de datos del puerto serie que debe coincidir con los ajustes de tu radio.',
    data_bits: 'Bits de datos', data_bits_tip: 'Número de bits de datos utilizados para comunicarse con la interface CAT del equipo (generalmente ocho).',
    default_value: 'Por defecto', seven: 'Siete', eight: 'Ocho',
    stop_bits: 'Bits de parada', stop_bits_tip: 'Número de bits de parada de la interfaz CAT del equipo (consulte su manual).',
    one: 'Uno', two: 'Dos',
    handshake: 'Handshake', handshake_tip: 'Protocolo de control de flujo entre este ordenador y la interfaz CAT del equipo (normalmente "Ninguno", pero algunos requieren "Hardware").',
    handshake_none: 'Ninguno', hardware: 'Hardware',
    force_control_lines: 'Forzar "Control de Líneas"', force_control_lines_tip: 'Control especial de líneas de control de puertos CAT.',
    high: 'Alto', low: 'Bajo',
    test_cat: 'Probar CAT',
    test_cat_tip: 'Intenta conectar con el equipo con estos ajustes. El botón se pondrá verde si la conexión funciona, o rojo si hay un problema.',
    test_ptt: 'Probar PTT',
    test_ptt_tip: 'Intenta activar el transmisor.\nPulse otra vez para desactivarlo. Normalmente no debe\nsalir potencia, porque no se genera audio en ese momento.\nCompruebe que las indicaciones de TX del equipo y de la\ninterfaz son las esperadas.',
    ptt_method: 'Método de PTT',
    vox_tip: 'Sin activación de PTT: el VOX automático del equipo conmuta el transmisor. Úselo si no tiene una interfaz de radio.',
    dtr_tip: 'Usa la línea DTR del RS-232 para conmutar el PTT del equipo; requiere hardware que adapte la línea. Algunas interfaces comerciales también usan este método. Puede usarse la línea DTR del puerto serie del CAT o la de otro puerto serie.',
    cat_tip: 'Algunos equipos admiten PTT por comandos CAT;\nuse esta opción si el suyo lo admite y no tiene\notra interfaz para el PTT.',
    rts_tip: 'Usa la línea RTS del RS-232 para conmutar el PTT del equipo; requiere hardware que adapte la línea. Algunas interfaces comerciales también usan este método. Puede usarse la línea RTS del puerto serie del CAT o la de otro puerto serie. Esta opción no está disponible en el puerto del CAT cuando se usa control de flujo por hardware.',
    ptt_port_tip: 'Puerto serie RS-232 usado para el PTT; disponible cuando arriba se elige DTR o RTS. Puede ser el mismo que el del control CAT.',
    the_cat_port: 'el puerto del CAT',
    audio_source: 'Fuente de audio de transmisión',
    audio_source_tip: 'Algunos equipos pueden elegir la entrada de audio con un comando CAT;\neste ajuste elige qué entrada se usará\n(si está disponible, suele ser mejor Rear/Data).',
    hamlib_library: 'Biblioteca Hamlib:',
    hamlib_library_tip: 'Dónde está la biblioteca Hamlib. Vacío: la que instaló Actualizar Hamlib o, si no, la del sistema; sirve la de WSJT-X (libhamlib-4.dll en su carpeta bin en Windows).',
    hamlib_missing: 'Sin biblioteca Hamlib (%1): solo Hamlib NET rigctl y VOX.',
    hamlib_missing_omnirig: 'Sin biblioteca Hamlib (%1): solo Hamlib NET rigctl, OmniRig y VOX.',
    in_use: 'En uso:',
    update_hamlib: 'Actualizar Hamlib',
    update_hamlib_tip: 'Descarga Hamlib %1, la versión con la que se probó este programa, de las publicaciones de Hamlib y la comprueba por su SHA256. Se usa desde el próximo inicio del programa, mientras Biblioteca Hamlib esté vacía; la biblioteca en uso se queda donde está.',
    revert_update: 'Revertir actualización',
    revert_update_tip: 'Volver, desde el próximo inicio del programa, a la biblioteca que la actualización reemplazó.',
    backed_up: 'Copia de seguridad:',
    backed_up_none: 'ninguna',
    downloading: 'Descargando…',
    after_restart: 'Se usará desde el próximo inicio del programa.',
    colors: 'Colores', decode_highlighting: 'Resaltado de decodificados',
    kind_cq: 'CQ en el mensaje', kind_my_call: 'Mi indicativo en el mensaje', kind_tx: 'Mensaje transmitido',
    kind_dxcc: 'Nuevo DXCC', kind_dxcc_band: 'Nuevo DXCC en banda',
    kind_grid: 'Nuevo locator', kind_grid_band: 'Nuevo locator en banda',
    kind_call: 'Nuevo indicativo', kind_call_band: 'Nuevo indicativo en banda',
    kind_continent: 'Nuevo continente', kind_continent_band: 'Nuevo continente en banda',
    kind_cq_zone: 'Nueva zona CQ', kind_cq_zone_band: 'Nueva zona CQ en banda',
    kind_itu_zone: 'Nueva zona ITU', kind_itu_zone_band: 'Nueva zona ITU en banda',
    fg_unset: 'color de letras sin fijar', bg_unset: 'color de fondo sin fijar',
    highlighting_tip: 'Active o desactive con las casillas; clic derecho en un elemento para cambiar o quitar el color de letras o de fondo, o para restablecerlo. Arrastre los elementos para cambiar su prioridad: cuanto más arriba, mayor.\n\nCada color de letras o de fondo puede estar fijado o sin fijar; sin fijar significa que ese tipo no lo asigna y pueden aplicarse elementos de menor prioridad.',
    foreground_color: 'Color de letras ...', unset_foreground: 'Quitar color de letras',
    background_color: 'Color de fondo ...', unset_background: 'Quitar color de fondo',
    reset_item: 'Restablece este elemento a los valores predeterminados',
    reset_1: 'Restablecer resaltado a Predeterminado 1', reset_2: 'Restablecer resaltado a Predeterminado 2',
    reset_tip: 'Restablece todos los elementos de arriba a sus valores y prioridades predeterminados.',
    rescan_log: 'Procesar nuevamente log ADIF', rescan_log_tip: 'Volver a leer el log ADIF para saber lo ya trabajado',
    by_mode: 'Destacar por modo', by_mode_tip: 'Marcar para señalar entidades DXCC, cuadrículas e indicativos nuevos por modo.',
    only_fields: 'Solo campos de locator buscados', only_fields_tip: 'Marcar para que el resaltado de locator solo se aplique a campos no trabajados',
    wae: 'Incluir entidades WAE adicionales', also_73: 'Resaltar también los mensajes con 73 o RR73',
    highlight_orange: 'Resaltar en naranja:', highlight_blue: 'Resaltar en azul:',
    highlight_orange_tip: 'Resalta indicativos o locators con fondo naranja. Deben separarse con comas, y tras cada indicativo debe haber una coma.\nUn prefijo de dos o tres caracteres termina en punto y coma (SP;), y un destino de CQ va entre comas (,EU,).',
    highlight_blue_tip: 'Resalta indicativos o locators con fondo azul. Deben separarse con comas, y tras cada indicativo debe haber una coma.\nUn prefijo de dos o tres caracteres termina en punto y coma (SP;), y un destino de CQ va entre comas (,EU,).',
    advanced: 'Avanzado', decoding: 'Decodificación', depth: 'Fase rápida:', preset: 'En segundo plano:',
    fast: 'Rápido', normal: 'Normal', deep: 'Profundo',
    economy: 'Económico', recommended: 'Recomendado', maximum: 'Máximo',
    band_from: 'Desde, Hz:', band_to: 'Hasta, Hz:',
    reporting: 'Reportes', network_services: 'Servicios de red',
    psk: 'Activar informes a PSK Reporter', antenna: 'Antena:',
    udp_group: 'Servidor UDP', udp_server: 'Servidor UDP:', udp_port: 'Número de puerto del servidor UDP:',
    accept_udp: 'Aceptar solicitudes UDP',
    secondary_udp: 'Servidor UDP secundario', adif_broadcast_enabled: 'Activar la difusión ADIF de contactos registrados',
    server_name: 'Nombre del servidor o dirección IP:', server_port: 'Número de puerto del servidor:',
    web_group: 'Interfaz web', web_lan: 'Abrir esta página a la red local',
    web_lan_hint: 'La línea de estado muestra entonces la dirección para los demás dispositivos. Quien abre la página controla la estación, incluida la transmisión.',
    web_lan_tip: 'Desactivado: la página se sirve solo a este equipo. Activado: también a los de la red local, en la dirección de este equipo y el mismo puerto. Iniciado con --listen, el programa usa la dirección indicada ahí y esto no cambia nada. La versión de ventana sirve la página solo mientras esté activado.',
    web_names: 'Nombres en la red:',
    web_names_tip: 'Nombres con los que se abre la página además de la dirección de este equipo, como el que le da un proxy de la red (ft.lan); varios se separan con espacios. Con un nombre que no esté aquí la página no se abre, para que un sitio de internet no llegue a la estación con un nombre propio.',
    filter_tab: 'Filtro de países', country_filter_group: 'Filtro de países',
    filter_exclude: 'Excluir: ocultar los países excluidos y no trabajarlos nunca',
    filter_hunt: 'Buscados: mostrar solo los países buscados',
    filter_continents: 'Solo los continentes:',
    continents: ['África', 'Antártida', 'Asia', 'Europa', 'N. América', 'Oceanía', 'S. América'],
    filter_explained: 'Decide por entidad DXCC, no por coincidencia de texto. Un país está como mucho en una lista. Un país excluido se oculta de Actividad en la banda y de Frecuencia RX, no se pasa a otros programas por UDP y no se trabaja: el secuenciador no le responde envíe lo que envíe, no entra en Indicativo DX y no se le envía ningún mensaje. Sus estaciones quedan excluidas estén donde estén, por su indicativo de origen: con Estados Unidos excluido, también DL/K1ABC en Alemania y K1ABC/MM en el mar. Buscados muestra solo los países buscados y va primero: al desactivarlo, las exclusiones ocultan lo que ocultaban. Buscados y los continentes solo ocultan, y miran desde dónde opera la estación: el secuenciador no inicia nada con una estación oculta por ellos, un QSO en curso continúa, y a esa estación aún se la puede llamar a mano. También ocultan un decodificado cuyo país no puede determinarse: texto libre o un indicativo <...> sin resolver.',
    find_country: 'Escriba para buscar un país…',
    show_all: 'Todos', show_excluded: 'Excluidos: %1', show_wanted: 'Buscados: %1',
    untick_shown: 'Desmarcar los mostrados',
    col_exclude: 'Excluir', col_hunt: 'Buscado', col_country: 'País',
    exclude_country: 'Excluir: %1', hunt_country: 'Buscado: %1',
    not_in_cty: '%1 — no está en cty.dat',
    no_cty: 'No hay cty.dat, así que no hay países que marcar y el filtro no puede distinguirlos.',
    hunt_empty: 'Buscados no hace nada hasta que se marca algún país.',
    quick_exclude: 'Excluir (%1)',
    quick_exclude_tip: 'Ocultar los países excluidos y no trabajarlos nunca. Las listas están en Ajustes, Filtro de países.',
    quick_hunt: 'Buscados (%1)',
    quick_hunt_tip: 'Mostrar solo los países buscados. Al desactivarlo, las exclusiones quedan como están.',
    quick_continents: 'Continentes:',
    quick_continents_tip: 'Mostrar solo los continentes pulsados; si no hay ninguno, todos.',
    site_tab: 'Sitio de diplomas', callbook_tab: 'Callbook', automation_tab: 'Automatización', site_enabled: 'Enviar los QSO registrados a uahamaward.com',
    websocket_port: 'Puerto WebSocket:',
    language_tab: 'Idioma', language: 'Idioma de la interfaz:',
    off: 'desactivado',
    qrz_user: 'Usuario de QRZ.com:', password: 'Contraseña:',
    config_dir: 'Los ajustes, el log y cty.dat están en %1',
    receiving: 'Recibiendo', playback: 'Reproduciendo grabaciones', monitor_off: 'Sin escuchar',
    tx_status: 'TX: %1', last_tx: 'Última TX: %1', simulated: '(una grabación: no sale nada)',
    rig_none_status: 'Equipo: ninguno', rig_connected: 'Equipo: %1 MHz', rig_off: 'Equipo: sin conexión',
    clipping: 'saturación %1 %',
    filter_status: 'Filtro: %1 (%2 ocultos)',
    status_hunting: 'buscados %1', status_excluding: 'excluidos %1',
    site_connected: 'UaHam: conectado, %1 enviados', site_waiting: 'UaHam: esperando en %1', site_unsent: ', %1 sin enviar',
    connected_on_port: 'conectado en el puerto %1', waiting_on_port: 'esperando un navegador en el puerto %1',
    site_error: 'Error: %1',
    add_qrz: 'Añada una cuenta de QRZ.com en Ajustes → Callbook para ver quién es.',
    open_qrz: 'Abrir en qrz.com', qrz_failed: 'QRZ.com: %1',
    logged: 'QSO con %1 registrado', logged_simulated: 'QSO con %1 completo (una grabación: no se registra)',
    playback_done: 'Grabaciones reproducidas',
    new_entity: 'país nuevo', new_square: 'cuadrícula nueva', worked_before: 'ya trabajado',
    cq_elsewhere: 'un CQ para otros', background_wave: 'hallado después del plazo de respuesta',
    low_confidence: 'hallado dando por sabida una parte, y encaja mal con la señal',
    doubt_square: 'la cuadrícula no está en el país del indicativo: lo más probable es que nadie lo haya enviado',
    doubt_no_country: 'ningún país tiene este indicativo: lo más probable es que nadie lo haya enviado',
    doubt_hash_square: 'una cuadrícula de un indicativo oído solo como hash: lo más probable es que nadie lo haya enviado',
    doubt_rover: 'una estación rover, /R, trabaja concursos de VHF, no esta banda: lo más probable es que nadie lo haya enviado',
    doubt_free_text: 'texto libre de trece caracteres sin espacios: lo más probable es que nadie lo haya enviado',
    doubt_telemetry: 'telemetría, que casi nunca se envía en el aire: lo más probable es que nadie lo haya enviado',
    doubt_contest: 'un intercambio de concurso de un indicativo no oído de otro modo: fuera de un concurso, lo más probable es que nadie lo haya enviado',
    doubt_hash_fox: 'un mensaje de DXpedición de un Fox oído solo como hash: lo más probable es que nadie lo haya enviado',
    set_call: 'Indique Mi indicativo y Mi locator en Ajustes.',
  },
  it: {
    offline: 'Nessuna connessione con il programma. Nuovo tentativo…',
    mode: 'Modo', band: 'Banda', mhz: 'MHz', hz: 'Hz',
    open_recordings: 'Apri registrazioni…', settings: 'Impostazioni',
    select: 'Seleziona', select_tip: 'Sceglietela tra le cartelle del computer su cui gira il programma.',
    up: 'Su', up_tip: 'La cartella che contiene questa', places: 'Luoghi', look_in: 'Cerca in:',
    file: 'File', view_menu: 'Vista', decode_menu: 'Decodifica', settings_menu: 'Impostazioni…',
    delete_saved: 'Elimina tutti i file *.wav e *.c2 salvati', confirm_delete: 'Conferma eliminazione',
    delete_saved_ask: 'Eliminare davvero tutti i file *.wav e *.c2 in "%1"?',
    delete_saved_note: 'Si eliminano solo le registrazioni fatte da "Salva": gli altri file restano.',
    yes: 'Sì', no: 'No',
    enable_ap: 'Abilita AP',
    wide_graph: 'Grafico ampio', wide_graph_tip: 'Mostra la cascata',
    dark_style: 'Usa lo stile scuro',
    agcc: 'AGCc',
    agcc_tip: "Compensazione dell'AGC: uniforma il guadagno del ricevitore all'inizio di ogni periodo. Per un ricevitore con l'AGC attivo.",
    save_menu: 'Salva', save_none: 'Nessuno', save_decoded: 'Salva decodificato', save_all: 'Salva tutto',
    remove_after_30_days: 'Rimuovi i file salvati dopo 30 giorni',
    all_txt_one: 'Non dividere ALL.TXT', all_txt_yearly: 'Dividi ALL.TXT annualmente',
    all_txt_monthly: 'Dividi ALL.TXT mensilmente', all_txt_off: 'Disabilita la scrittura di ALL.TXT',
    help_menu: 'Aiuto', about: 'Informazioni su FT Station', author_role: 'Ingegnere del software',
    disclaimer: "FT Station è fornito senza alcuna garanzia. Lo usate a vostro rischio: l'autore non risponde di alcun danno causato dal suo uso.",
    band_activity: 'Attività di Banda', rx_frequency: 'Frequenza RX', number: '#', message: 'Messaggio',
    controls: 'Controlli', start: 'Inizio', start_tip: 'Frequenza al bordo sinistro della cascata',
    bins_per_pixel: 'Bins/Pixel', bins_per_pixel_tip: 'Fattore di compressione per la scala di frequenza',
    n_avg: 'N Avg', n_avg_tip: 'Numero di FFT mediate (regola la velocità di scorrimento della cascata)',
    palette: 'Tavolozza', palette_tip: 'Seleziona la tavolozza della cascata',
    flatten: 'Appiattisci', flatten_tip: 'Appiattisce la linea di base dello spettro sulla banda decodificata.',
    gain: 'Guadagno', gain_tip: 'Guadagno della cascata', zero: 'Zero', zero_tip: 'Zero della cascata',
    time_stamp: 'Time stamp', time_stamp_tip: "Posizione del timestamp sopra ogni riga dell'intervallo",
    stamp_off: 'Spento', stamp_left: 'Sinistro', stamp_right: 'Destro', wf_bars: 'Barre', wf_freq: 'Freq',
    spec_current: 'Attuale', spec_cumulative: 'Cumulativo', spec_linear_avg: 'Media lineare', spec_tip: 'Seleziona i dati per la visualizzazione spettrale',
    smooth: 'Smussa', smooth_tip: 'Livellamento dello spettro medio lineare',
    spec_percent: 'Spec', spec_percent_tip: 'Imposta la dimensione frazionaria dello spettro in questa finestra.',
    spec_gain: 'Guadagno Spettro', spec_zero: 'Zero dello spettro',
    log_qso: 'Log QSO',
    log_qso_tip: 'Scrive un QSO nel log: la finestra mostra che cosa vi andrà, e OK lo scrive.',
    monitor: 'Monitor', erase: 'Cancella', enable_tx: 'Abilita Tx', halt_tx: 'Ferma Tx',
    stop: 'Stop', stop_tip: 'Smetti di ascoltare o di riprodurre le registrazioni.',
    tune: 'Accorda', tune_tip: 'Attiva / disattiva un tono Tx puro', seconds_left: '%1 s',
    pwr: 'Pwr', pwr_tip: 'Guadagno digitale di trasmissione %1 dB',
    erase_tip: 'Cancella la finestra a destra. Fare doppio clic per cancellare entrambe le finestre.',
    decode: 'Decodifica', decode_tip: 'Decodifica il periodo Rx più recente alla frequenza QSO',
    auto_cq: 'Auto CQ', auto_call: 'Auto chiamata', auto_queue: 'Auto coda',
    dx_call: 'Nominativo DX', dx_grid: 'Locatore DX', reports: 'Rapporti', sent_rcvd: 'inv. %1, ric. %2',
    bearing: 'Az: %1   %2 km',
    lookup_tip: 'Cerca il nominativo nel database.\nClic destro: cerca il nominativo su QRZ.com.',
    add_tip: 'Aggiungi nominativo e locatore al database.\nClic destro: cerca il nominativo su hamqth.com.',
    add_to_call3: 'Aggiungi a CALL3.TXT', call3_replace: '%1\nè già in CALL3.TXT, desideri sostituirlo?',
    dx_call_tip: 'Nominativo stazione da collegare', dx_grid_tip: 'Locatore della stazione da collegare',
    report: 'Rapporto', db: 'dB',
    report_tip: 'Rapporto segnale: rapporto segnale-rumore nella larghezza di banda di riferimento di 2500 Hz (dB).',
    meter_power: 'Pwr', meter_power_tip: 'Potenza di uscita letta dalla radio, rispetto alla sua potenza massima.',
    meter_swr: 'ROS', meter_swr_tip: 'ROS letto dalla radio: giallo oltre 1,5, rosso oltre 2.',
    meter_alc: 'ALC',
    meter_alc_tip: 'ALC letto dalla radio; in FT8 è meglio che non intervenga. La scala è quella della radio: da 0 a 1 per la maggior parte, da 0 a 5 sul TS-480.',
    callers: 'Chiamanti', next_caller: 'Prossimo chiamante', next_caller_tip: 'Rispondi alla prima stazione in attesa nella coda',
    caller_tip: 'Doppio clic: rispondi a questa stazione',
    caller_calling: 'chiama', caller_working: 'in QSO', caller_postponed: 'rimandato',
    caller_back: 'tornato', caller_back_roger: 'tornato, serve RR73', caller_logged: 'a log', caller_gone: 'andato', caller_gone_tried: 'andato, nessuna risposta',
    pounce: 'Agguato',
    cq_only: 'Solo CQ', cq_only_tip: 'Solo messaggi CQ.',
    cq_73: 'CQ/73', cq_73_tip: 'Solo messaggi CQ o 73.',
    pounce_tip: 'Con questa opzione e un nominativo nel campo Nominativo DX, la stazione viene chiamata appena la si sente chiamare CQ o inviare 73. Abilita Tx deve essere attivo: fino ad allora non esce nulla.',
    hold_tx: 'Blocca la Freq Tx', tx_first: 'Tx pari/1º',
    hound_button_tip: 'Attiva o disattiva il modo Hound di FT8.',
    rx_all_freqs: 'Rx Tutte le freq', rx_all_freqs_tip: 'Decodifica anche gli altri Hound che chiamano sopra i 1000 Hz audio',
    hound: 'Hound', hound_tip: 'Modo DXpedition di FT8: operatore Hound che chiama il DX.',
    hound_watchdog_label: 'HWD:%1m', special_activity: 'Attività operativa speciale',
    call_info: 'Info chiamata',
    heard_by_tab: 'Mi sentono', heard_by_ask: 'Chiedi a PSK Reporter',
    heard_by_ask_tip: 'Ogni cinque minuti mentre trasmettete, e per dieci minuti dopo, chiede a pskreporter.info chi ha sentito il vostro nominativo. Si invia solo il nominativo. Le stazioni che vi rispondono in aria compaiono qui anche senza.',
    heard_by_setting: 'Chiedi a PSK Reporter chi mi sente (scheda "Mi sentono")', heard_by_asked: 'chiesto alle %1 UTC',
    heard_by_none: "Nessuno nell'ultima mezz'ora. Qui compaiono le stazioni che vi rispondono in aria e, con la casella spuntata, le segnalazioni di PSK Reporter su di voi.",
    heard_by_summary: 'Stazioni: %1, paesi: %2 negli ultimi 30 minuti', heard_by_farthest: '; la più lontana %1, %2 km',
    heard_balance: 'Vi sentono a %1 dB rispetto a come li sentite voi (mediana; stazioni: %2)',
    heard_weak: "Vi sentono %1 dB peggio di come li sentite voi (mediana; stazioni: %2). Se la vostra potenza è simile alla loro, controllate il livello audio e l'ALC, l'antenna e il ROS.",
    heard_by_columns: 'UTC|Nominativo|Paese|Locatore|km|dB|Banda|Tx Hz|Via', heard_by_air: 'in aria',
    ignore_tab: 'Ignora', ignored_stations: 'Stazioni ignorate',
    ignored_tip: "Un nominativo in questa lista, messo da Ignora auto o a mano, non compare in Attività di Banda a meno che non vi chiami, e l'automa non gli risponde né lo chiama. Un nominativo per riga.",
    auto_ignore: 'Ignora auto',
    auto_ignore_tip: 'Se il watchdog Tx scade mentre Auto chiamata chiama una stazione, questa viene aggiunta alla lista degli ignorati.',
    add_station: 'Aggiungi Stazione', add_station_tip: 'Aggiungi il Nominativo DX attuale alla lista delle stazioni ignorate.',
    add_to_perm_ignore: 'Ignora sempre',
    add_to_perm_ignore_tip: 'Aggiungi la lista attuale degli ignorati a quella permanente nelle impostazioni (aggiunge soltanto, non toglie mai).',
    clear: 'Cancella', clear_ignore_tip: 'Svuota la lista delle stazioni ignorate: vi resta solo quella permanente.',
    ignore_station: 'Ignora stazione', ignore_station_tip: 'Aggiungi la stazione alla lista temporanea degli ignorati.',
    others_tab: 'Altro', mode_switching: 'Cambio di modo', smart_mode_switching: 'Cambio di modo intelligente',
    mode_switching_smart_tip: 'Auto chiamata per tanti periodi senza nessuno da chiamare, poi Auto CQ per tanti CQ senza risposta, e da capo.\n\nClic sinistro: attiva o disattiva il cambio di modo.\nClic destro: attiva il cambio di modo intelligente.\nIl modo intelligente disattiva Blocca la Freq Tx durante il ciclo di Auto chiamata e cerca una frequenza libera prima del primo Auto CQ.',
    mode_now: 'Cambia ora', mode_now_tip: 'Passa subito da Auto CQ ad Auto chiamata.',
    free_freq_auto: 'Auto', free_freq_tip: "Imposta automaticamente la frequenza Tx analizzando l'attività della banda.",
    free_freq_after: 'Cerca freq libera dopo cambio auto di banda/modo', free_freq_wide: 'Largo (200-3000)', free_freq_narrow: 'Stretto (500-2000)',
    free_freq_follow: 'Tieni la Tx su una frequenza tranquilla', free_freq_follow_tip: 'Con la Tx abilitata e nessun QSO in corso, sposta la frequenza Tx nel punto più tranquillo del vostro mezzo minuto nella cascata quando la sua è di 10 dB più rumorosa. Non con "Blocca la Freq Tx". Anche "Auto" guarda la cascata di quel mezzo minuto.',
    free_freq_hint: 'Un clic sceglie una volta, adesso, e la barra di stato dice che cosa e perché. Il clic destro attiva o disattiva "Tieni la Tx su una frequenza tranquilla": il pulsante è verde finché è attivo e, con la Tx abilitata e nessun QSO in corso, la frequenza Tx si sposta da sola quando il suo punto è di 10 dB più rumoroso del più tranquillo.',
    free_moved_waterfall: '%1: Tx da %2 a %3 Hz, il punto più tranquillo della cascata nel vostro mezzo minuto',
    free_stays_waterfall: '%1: la Tx resta su %2 Hz, nel vostro mezzo minuto della cascata nessun punto è nettamente più tranquillo',
    free_moved_decodes: '%1: Tx da %2 a %3 Hz, lontano dai decodificati (il vostro mezzo minuto non è ancora stato ascoltato)',
    free_stays_decodes: '%1: la Tx resta su %2 Hz, nessun decodificato vicino (il vostro mezzo minuto non è ancora stato ascoltato)',
    free_none: '%1: nessuna frequenza Tx libera tra %2 e %3 Hz',
    filtering: 'Filtri',
    filtering_tip: 'Esclude da Attività di Banda e da Auto chiamata le stazioni filtrate dalle schede Filtri e Prefissi e dal Segnale min della scheda Altro. Chi ci chiama e la stazione in QSO si vedono sempre.',
    alerts_tab: 'Avvisi', enable_alerts: 'Abilita avvisi sonori',
    enable_alerts_tip: "Attiva o disattiva gli avvisi sonori. Si sentono sul dispositivo audio predefinito, ma non finché l'uscita della radio è quel dispositivo.",
    audio_alerts: 'Avvisi sonori',
    alert_continent: 'Nuovo Continente', alert_continent_band: 'Nuovo Continente sulla Banda', alert_dxcc: 'Nuovo DXCC', alert_dxcc_band: 'Nuovo DXCC sulla Banda',
    alert_cq_zone: 'Nuova Zona CQ', alert_cq_zone_band: 'Nuova zona CQ in banda', alert_itu_zone: 'Nuova Zona ITU', alert_itu_zone_band: 'Nuova zona ITU in banda',
    alert_grid: 'Nuovo locatore', alert_grid_band: 'Nuovo locatore in banda', alert_my_call: 'Mio nominativo',
    alert_wanted: 'Nominativi, locatori, prefissi e chiamate dirette cercati', alert_dx_call: 'Nominativo DX o Locatore DX nel messaggio', alert_cq: 'CQ nel messaggio',
    alert_wanted_tip: 'Nominativi, locatori, prefissi e chiamate dirette cercati. Questa categoria usa le voci di "Evidenzia in arancione" ed "Evidenzia in blu".',
    test_alerts: 'Prova', test_alerts_tip: 'Prova i suoni degli avvisi.',
    alert_note_1: 'Gli avvisi si sentono sul dispositivo audio predefinito (di solito gli altoparlanti del PC).',
    alert_note_2: 'Assicuratevi che la radio NON sia collegata tramite il dispositivo predefinito: ft-station non li riproduce sul dispositivo di uscita della radio.',
    alert_note_3: "Fate impostazioni sensate nella scheda Colori, per vedere quale messaggio ha fatto scattare l'avviso.",
    alert_note_4: '"Nominativi, locatori, prefissi e chiamate dirette cercati" usa le voci di "Evidenzia in arancione" ed "Evidenzia in blu".',
    alert_note_page: 'Anche questa pagina li riproduce, finché è aperta su un computer diverso da quello del programma.',
    new_alerts_tip: 'Se una stazione che chiama CQ corrisponde alla selezione, si sente un suono e i suoi dati vanno nel registro degli avvisi.',
    custom_alerts: 'Avvisi personalizzati',
    custom_alerts_tip: 'Qui potete definire criteri propri per gli avvisi.\nI testi separati da virgole si confrontano con le stazioni che chiamano CQ.\nPossono essere prefissi, suffissi o nominativi interi.\nEsempio: SP,SQ,HF,SQ9FVE,FVE',
    alerts_log: 'Registro avvisi', alerts_log_tip: 'Qui si vede tutta la cronologia degli avvisi.',
    prefixes_tab: 'Prefissi', new_on_band: 'Nuovo in banda', new_any: 'Nuovo',
    new_on_band_tip: 'In Attività di Banda si vedranno solo le stazioni con Nominativo/DXCC/Continente... nuovo in banda',
    new_any_tip: 'In Attività di Banda si vedranno solo le stazioni con Nominativo/DXCC/Continente... nuovo',
    news_call: 'Nominativo', news_dxcc: 'DXCC', news_continent: 'Continente', news_grid: 'Locatore', news_cq_zone: 'Zona CQ', news_itu_zone: 'Zona ITU',
    min_signal: 'Segnale min', min_signal_tip: 'Mostra solo le stazioni con segnale più forte di... A -30 è disattivato.',
    prefix_filter: 'Filtro prefissi:',
    prefix_filter_tip: 'Regola il filtro dei prefissi\n- Spento: nessun filtro\n- Escludi: esclude i prefissi elencati\n- Includi: include solo i prefissi elencati',
    mode_off: 'Spento', mode_include: 'Includi', mode_exclude: 'Escludi', mode_show_only: 'Mostra solo', mode_prefer: 'Preferisci',
    prefix_lines: 'Prefissi per banda:',
    prefix_lines_tip: "Lista di prefissi e DXCC da includere o escludere in Attività di Banda.\nSi possono usare prefissi o nomi DXCC in inglese (preceduti da '+').\nOgni riga contiene le voci di una banda.\nEsempio:\n80m:SP,GB,DE\n40m:+poland,+england,+germany",
    cq_dx_from: 'Ignora CQ DX da:', cq_dx_from_tip: 'Con questa opzione si ignorano le stazioni del vostro continente che chiamano CQ DX.',
    cq_targets: 'Destinazioni CQ',
    cq_targets_tip: 'Qui si possono includere o escludere destinazioni CQ specifiche, ad es. CQ EU, CQ SP ecc.\nCon "Mostra solo" si vedono solo le stazioni con una destinazione CQ in lista.\nCon "Preferisci" le destinazioni in lista hanno la precedenza sulle altre.',
    cq_target_list_tip: 'Lista di destinazioni CQ separate da virgole.\nEsempio: NA,AS,JA,TEST,VK',
    filter_callers: 'Applica i filtri alle stazioni che ci chiamano',
    filter_callers_tip: 'Chiamando CQ, controlla se la stazione che risponde ha superato i filtri.\nSe no, il programma non le risponde automaticamente.',
    auto_call_turn: 'Auto chiamata #', auto_cq_turn: 'Auto CQ #',
    alternate: 'Auto CQ alterna pari/dispari',
    alternate_tip: "Con il cambio di modo attivo, alterna Tx pari/dispari all'inizio di ogni ciclo di Auto CQ.",
    treat_73: 'Tratta i 73 come CQ',
    treat_73_tip: 'Con "Solo CQ" attivo, include le stazioni che inviano 73/RR73. Auto chiamata le chiama come se fossero CQ.',
    priority: 'Priorità:',
    priority_tip: "Chi chiama per primo Auto chiamata. Prima paese nuovo: un paese nuovo, poi un quadrato nuovo, poi il più lontano, poi il più forte. Ultimo decodificato: l'ultima stazione decodificata. Forza del segnale: la più forte. Distanza: la più lontana.",
    new_country_first: 'Prima paese nuovo', last_decoded: 'Ultimo decodificato',
    strongest: 'Forza del segnale', farthest: 'Distanza',
    mode_switch_label: 'MS %1/%2',
    ignore_list: 'Lista ignorati', permanent_ignore: 'Lista permanente degli ignorati:',
    permanent_ignore_tip: "Questi nominativi entrano nella lista degli ignorati all'avvio, con «Cancella» e appena aggiunti qui.",
    reset_interval: 'Intervallo di azzeramento della lista, minuti:',
    generate: 'Genera msg standard', generate_tip: 'Genera messaggi standard per un QSO minimo',
    next: 'Prossimo', next_tip: 'Accoda il prossimo messaggio Tx', next_tx: 'Prossimo %1',
    send_next_tip: 'Invia questo messaggio nel prossimo intervallo Tx',
    now: 'Ora', now_tip: 'Passa a questo messaggio Tx ADESSO',
    free_text_tip: "Inserite un messaggio di testo libero (massimo 13 caratteri)\no scegliete una macro dall'elenco a discesa.\nPremete INVIO per aggiungere il testo attuale alle\nmacro. L'elenco si modifica in Impostazioni (F2).",
    tx1_double_tip: "Doppio clic per usare o no il messaggio Tx1 all'inizio di un QSO con una stazione",
    tx4_double_tip: 'Doppio clic per alternare i messaggi RRR e RR73 in Tx4\nRR73 va usato solo quando si è ragionevolmente sicuri che non serviranno ripetizioni',
    tx5_double_tip: 'Doppio clic per tornare al messaggio 73 standard',
    tx5_right_tip: 'Clic destro per mantenere il testo libero di Tx5',
    tx_macros: 'Macro Tx', tx_macros_tip: 'Impostazione dei messaggi di testo libero', new_macro: 'Nuova macro',
    tx5_macros: 'Macro di Tx5',
    add: 'Aggiungi', delete: 'Elimina',
    country_filter: 'Filtro paesi:', decodes_hidden: 'Decodificati nascosti:',
    qsos_sent: 'QSO inviati:', reset_counters: 'Azzera contatori', lookup: 'Cerca', qrz_lookup: 'Cerca su QRZ.com',
    open_hint: 'Una cartella di file «Salva tutto» di WSJT-X, o un file .wav, sul computer su cui gira il programma.',
    realtime: "Al ritmo dell'aria, cascata compresa",
    cancel: 'Annulla', play: 'Riproduci', ok: 'OK',
    log_confirm: 'Fare clic su OK per confermare il seguente QSO:',
    log_call: 'Nominativo', log_start: 'Inizio', log_end: 'Fine',
    log_time_tip: 'UTC: giorno/mese/anno ore:minuti:secondi',
    log_freq_tip: 'La frequenza di trasmissione, MHz',
    rpt_sent: 'Rpt Inviato', rpt_rcvd: 'Rpt ricevuto', log_grid: 'Locatore', log_name: 'Nome',
    tx_power: 'Potenza Tx', retain: 'Mantieni', comments: 'Commenti', log_pick: 'QSO',
    log_no_call: 'Attenzione: il campo Nominativo DX è vuoto.',
    log_bad_time: '%1: giorno/mese/anno ore:minuti:secondi, UTC.',
    log_bad_freq: 'Banda: la frequenza di trasmissione, in MHz.',
    log_bad_grid: 'Locatore: quattro o sei caratteri, o nessuno.',
    log_logged: "%1 è già nel log: OK scrive il QSO un'altra volta.",
    log_logged_waiting: "%1 è già nel log e andrà al sito appena la sua pagina si connette: OK scrive il QSO un'altra volta.",
    log_complete: 'Lo scambio è completo: entrambi i rapporti sono passati.',
    log_no_report: 'Lo scambio non è completo: il loro rapporto non è arrivato.',
    log_not_sent: 'Lo scambio non è completo: il nostro rapporto non è partito.',
    log_not_acked: 'Lo scambio non è completo: non hanno confermato il nostro rapporto.',
    log_not_rogered: 'Lo scambio non è completo: non abbiamo confermato il loro rapporto.',
    general: 'Generale', station_details: 'Dettagli Stazione', my_call: 'Mio Nominativo:', my_grid: 'Mio locatore:',
    display: 'Visualizzazione', blank_line: 'Riga vuota tra i periodi di decodifica',
    blank_line_tip: "Includere una linea di separazione tra i periodi nella finestra dell'attività della banda.",
    blank_line_time: 'Mostra riga vuota con timestamp',
    blank_line_time_tip: 'Mostra la linea di separazione tra i periodi con il timestamp del periodo di decodifica.',
    principal_prefix: 'Mostra il prefisso principale invece del nome del country',
    behavior: 'Comportamento', rr73: 'RR73 invece di RRR',
    tx_qsy_allowed: 'Consenti cambi di frequenza Tx durante la trasmissione',
    tx_qsy_allowed_tip: 'Alcuni rig non sono in grado di elaborare i comandi CAT durante la trasmissione. Ciò significa che se stai operando in modalità split potresti dover deselezionare questa opzione.',
    quick_call: 'Il doppio clic su un nominativo abilita la Tx', quick_call_tip: 'Modalità di trasmissione automatica.',
    clock_group: 'Orologio',
    clock_sync: "Prendi l'ora da server di tempo (SNTP)",
    clock_sync_tip: "FT8 e FT4 richiedono un orologio entro un secondo da UTC. Il programma interroga i server ogni 15 minuti e tiene con essi un'ora propria: i periodi, la trasmissione, il log. L'orologio del computer resta com'è, quindi non servono diritti di amministratore.",
    time_servers: 'Server di tempo:',
    time_servers_tip: 'Nomi di server NTP, con :porta se non è 123; più nomi si separano con spazi. Si usa quello che risponde più in fretta.',
    clock_label: 'Orologio %1 s', clock_tip: "UTC secondo %1: %2 s dall'orologio del computer",
    clock_asking: 'Orologio: in richiesta', clock_no_server: 'Orologio: nessun server',
    tx_watchdog: 'Watchdog Tx, minuti:', watchdog_off: '0: disattivato',
    watchdog_label: 'WD:%1m', runaway: 'Watchdog Tx scaduto',
    tune_watchdog: 'Watchdog accordo, secondi:',
    audio: 'Audio', soundcard: 'Scheda audio', input: 'Ingresso:', output: 'Uscita:', channel: 'Canale:',
    mono: 'Mono', left: 'Sinistro', right: 'Destro', tx_level: 'Livello Tx, dB:',
    system_default: 'Predefinito di sistema',
    save_directory: 'Cartella di salvataggio', location: 'Posizione:',
    radio: 'Radio', rig: 'Rig:', rig_none: 'Nessuno', cat_control: 'Controllo CAT',
    host: 'Host:', port: 'Porta:', rig_mode_none: "Lascia com'è",
    split_operation: 'Operazione in split', split_none: 'Nessuno', split_none_tip: 'Non usare lo split (non raccommandato).',
    split_rig: 'Radio', split_rig_tip: "Usa VFO A+B per operare in split (funziona con molti rig, ma richiede l'uso di entrambi i VFO).",
    split_fake_it: 'Simulato',
    split_fake_it_tip: 'Usa solo VFO A per operare in split (il programma cambia temporaneamente il QRG del rig durante la trasmissione).',
    rig_data: 'Dati della radio', pwr_and_swr: 'Leggi e mostra PWR e ROS',
    pwr_and_swr_tip: "Legge e mostra potenza e ROS della radio in trasmissione. Anche l'ALC, se la radio lo legge; ciò che non può leggere non si vede.",
    halt_swr: 'Ferma Tx se ROS > 2,5', halt_swr_tip: 'Interrompe subito la trasmissione quando il ROS supera 2,5.',
    poll_interval: 'Intervallo di Interrogazione:', poll_suffix: 's',
    poll_interval_tip: 'Intervallo di interrogazione della radio. Con intervalli più lunghi i cambiamenti sulla radio si rilevano più tardi.',
    serial_port: 'Porta Seriale:', serial_port_tip: 'Porta Seriale usata per il controllo CAT.',
    network_server: 'Server di rete:',
    network_server_tip: "Nome host e porta del servizio di rete opzionali.\nLascia vuoto per un'impostazione predefinita ragionevole su questa macchina.\nFormati:\n\thostname:porta\n\tIPv4-indirizzo:porta\n\t[IPv6-address]:porta",
    usb_device: 'Dispositivo USB:',
    usb_device_tip: 'Identificazione opzionale del dispositivo.\nLasciare vuoto per un valore predefinito ragionevole per il rig.\nFormato:\n\t[VID[:PID[:VENDOR[:PRODOTTO]]]]',
    serial_port_parameters: 'Parametri Porta Seriale', baud_rate: 'Baud Rate:',
    baud_rate_tip: "Velocità dati della porta seriale che deve corrispondere all'impostazione della radio.",
    data_bits: 'Bit di dati', data_bits_tip: "Numero di bit di dati utilizzati per comunicare con l'interfaccia CAT della radio (in genere otto).",
    default_value: 'Predefinito', seven: 'Sette', eight: 'Otto',
    stop_bits: 'Bits di Stop', stop_bits_tip: "Numero di bit di stop dell'interfaccia CAT della radio (vedere il suo manuale).",
    one: 'Uno', two: 'Due',
    handshake: 'Handshake', handshake_tip: 'Protocollo di controllo di flusso tra questo computer e l\'interfaccia CAT della radio (di solito "Nessuno", ma alcune richiedono "Hardware").',
    handshake_none: 'Nessuno', hardware: 'Hardware',
    force_control_lines: 'Forza Linee di controllo', force_control_lines_tip: 'Controllo speciale delle linee di controllo della porta CAT.',
    high: 'Alto', low: 'Basso',
    test_cat: 'Test CAT',
    test_cat_tip: "Prova a collegarsi alla radio con queste impostazioni. Il pulsante diventa verde se la connessione riesce, rosso se c'è un problema.",
    test_ptt: 'Test PTT',
    test_ptt_tip: 'Tentare di attivare il trasmettitore.\nFai di nuovo clic per disattivare. Normalmente non dovrebbe esserci nessuna\npotenza in uscita poiché al momento non viene generato audio.\nVerificare che qualsiasi indicazione Tx sulla radio e / o sulla propria\ninterfaccia radio si comporti come previsto.',
    ptt_method: 'Metodo PTT',
    vox_tip: "Nessuna attivazione PTT: è il VOX automatico della radio ad azionare il trasmettitore. Da usare se non avete un'interfaccia radio.",
    dtr_tip: "Usa la linea DTR RS-232 per azionare il PTT della radio; serve un hardware che adatti la linea. Anche alcune interfacce commerciali usano questo metodo. Si può usare la linea DTR della porta seriale del CAT o quella di un'altra porta seriale.",
    cat_tip: 'Alcune radio supportano PTT tramite comandi CAT,\nusa questa opzione se la tua radio la supporta e non hai\naltra interfaccia hardware per PTT.',
    rts_tip: "Usa la linea RTS RS-232 per azionare il PTT della radio; serve un hardware che adatti la linea. Anche alcune interfacce commerciali usano questo metodo. Si può usare la linea RTS della porta seriale del CAT o quella di un'altra porta seriale. L'opzione non è disponibile sulla porta del CAT quando si usa il controllo di flusso hardware.",
    ptt_port_tip: 'La porta seriale RS-232 usata per il PTT; disponibile quando sopra è scelto DTR o RTS. Può essere la stessa del controllo CAT.',
    the_cat_port: 'la porta del CAT',
    audio_source: 'Sorgente audio di trasmissione',
    audio_source_tip: "Alcune radio possono selezionare l'ingresso audio utilizzando un comando CAT,\nquesta impostazione consente di selezionare quale ingresso audio verrà utilizzato\n(se disponibile, in genere l'opzione Posteriore / Dati è la migliore).",
    hamlib_library: 'Libreria Hamlib:',
    hamlib_library_tip: 'Dove si trova la libreria Hamlib. Vuoto: quella installata da Aggiorna Hamlib o, altrimenti, quella del sistema; va bene quella di WSJT-X (libhamlib-4.dll nella sua cartella bin su Windows).',
    hamlib_missing: 'Nessuna libreria Hamlib (%1): solo Hamlib NET rigctl e VOX.',
    hamlib_missing_omnirig: 'Nessuna libreria Hamlib (%1): solo Hamlib NET rigctl, OmniRig e VOX.',
    in_use: 'In uso:',
    update_hamlib: 'Aggiorna Hamlib',
    update_hamlib_tip: "Scarica Hamlib %1, la versione con cui questo programma è stato provato, dai rilasci di Hamlib e la verifica con lo SHA256. Si usa dal prossimo avvio del programma, finché Libreria Hamlib è vuoto; la libreria in uso resta dov'è.",
    revert_update: 'Ripristina aggiornamento',
    revert_update_tip: "Torna, dal prossimo avvio del programma, alla libreria sostituita dall'aggiornamento.",
    backed_up: 'Backup eseguito:',
    backed_up_none: 'nessuno',
    downloading: 'Scaricamento…',
    after_restart: 'In uso dal prossimo avvio del programma.',
    colors: 'Colori', decode_highlighting: 'Evidenziazione dei decodificati',
    kind_cq: 'CQ nel messaggio', kind_my_call: 'Mio nominativo nel messaggio', kind_tx: 'Messaggio Trasmesso',
    kind_dxcc: 'Nuovo DXCC', kind_dxcc_band: 'Nuovo DXCC sulla Banda',
    kind_grid: 'Nuovo locatore', kind_grid_band: 'Nuovo locatore in banda',
    kind_call: 'Nuovo Nominativo', kind_call_band: 'Nuovo nominativo in banda',
    kind_continent: 'Nuovo Continente', kind_continent_band: 'Nuovo Continente sulla Banda',
    kind_cq_zone: 'Nuova Zona CQ', kind_cq_zone_band: 'Nuova zona CQ in banda',
    kind_itu_zone: 'Nuova Zona ITU', kind_itu_zone_band: 'Nuova zona ITU in banda',
    fg_unset: 'colore testo non impostato', bg_unset: 'colore sfondo non impostato',
    highlighting_tip: 'Attivate o disattivate con le caselle; clic destro su una voce per cambiare o togliere il colore del testo o dello sfondo, o per ripristinarla. Trascinate le voci per cambiarne la priorità: più in alto, più alta.\n\nOgni colore di testo o di sfondo può essere impostato o no; non impostato significa che quel tipo non lo assegna e possono valere voci di priorità inferiore.',
    foreground_color: 'Colore del testo ...', unset_foreground: 'Togli colore del testo',
    background_color: 'Colore di sfondo ...', unset_background: 'Togli colore di sfondo',
    reset_item: 'Reimposta questa voce ai valori predefiniti',
    reset_1: 'Ripristina evidenziazione predefinita 1', reset_2: 'Ripristina evidenziazione predefinita 2',
    reset_tip: 'Riporta tutte le voci qui sopra ai valori e alle priorità predefiniti.',
    rescan_log: 'Rileggi il log ADIF', rescan_log_tip: 'Rilegge il log ADIF per sapere che cosa è già collegato',
    by_mode: 'Evidenzia per modalità', by_mode_tip: 'Spuntare per indicare nuove entità DXCC, quadrati e nominativi per modo.',
    only_fields: 'Solo campi locatore cercati', only_fields_tip: "Spuntare perché l'evidenziazione dei locatori valga solo per i campi non collegati",
    wae: 'Includi entità WAE extra', also_73: 'Evidenziare anche i messaggi con 73 o RR73',
    highlight_orange: 'Evidenzia in arancione:', highlight_blue: 'Evidenzia in blu:',
    highlight_orange_tip: 'Evidenzia nominativi o locatori con sfondo arancione. Vanno separati da virgole, e dopo ogni nominativo ci vuole una virgola.\nUn prefisso di due o tre caratteri finisce con il punto e virgola (SP;), e una destinazione CQ sta tra virgole (,EU,).',
    highlight_blue_tip: 'Evidenzia nominativi o locatori con sfondo blu. Vanno separati da virgole, e dopo ogni nominativo ci vuole una virgola.\nUn prefisso di due o tre caratteri finisce con il punto e virgola (SP;), e una destinazione CQ sta tra virgole (,EU,).',
    advanced: 'Avanzate', decoding: 'Decodifica', depth: 'Fase veloce:', preset: 'In background:',
    fast: 'Veloce', normal: 'Normale', deep: 'Profondo',
    economy: 'Economico', recommended: 'Consigliato', maximum: 'Massimo',
    band_from: 'Da, Hz:', band_to: 'A, Hz:',
    reporting: 'Segnalazioni', network_services: 'Servizi di rete',
    psk: 'Abilita segnalazioni a PSK Reporter', antenna: 'Antenna:',
    udp_group: 'Server UDP', udp_server: 'Server UDP:', udp_port: 'Porta del Server UDP:',
    accept_udp: 'Accetta richieste UDP',
    secondary_udp: 'Server UDP secondario', adif_broadcast_enabled: 'Abilita la diffusione ADIF dei contatti a log',
    server_name: 'Nome server o indirizzo IP:', server_port: 'Numero porta Server:',
    web_group: 'Interfaccia web', web_lan: 'Apri questa pagina alla rete locale',
    web_lan_hint: "La riga di stato mostra allora l'indirizzo per gli altri dispositivi. Chi apre la pagina controlla la stazione, trasmissione compresa.",
    web_lan_tip: "Disattivato: la pagina è servita solo a questo computer. Attivato: anche a quelli della rete locale, all'indirizzo di questo computer e alla stessa porta. Avviato con --listen, il programma usa l'indirizzo indicato lì e questo non cambia nulla. La versione a finestra serve la pagina solo finché è attivato.",
    web_names: 'Nomi nella rete:',
    web_names_tip: "Nomi con cui si apre la pagina oltre all'indirizzo di questo computer, come quello che le dà un proxy della rete (ft.lan); più nomi si separano con spazi. Con un nome che non è qui la pagina non si apre, così un sito di internet non può raggiungere la stazione con un nome suo.",
    filter_tab: 'Filtro paesi', country_filter_group: 'Filtro paesi',
    filter_exclude: 'Escludi: nascondi i paesi esclusi e non collegarli mai',
    filter_hunt: 'Cercati: mostra solo i paesi cercati',
    filter_continents: 'Solo i continenti:',
    continents: ['Africa', 'Antartide', 'Asia', 'Europa', 'N. America', 'Oceania', 'S. America'],
    filter_explained: 'Decide per entità DXCC, non per corrispondenza di testo. Un paese sta al massimo in una lista. Un paese escluso è nascosto da Attività di Banda e da Frequenza RX, non è passato ad altri programmi via UDP e non viene collegato: il sequenziatore non gli risponde qualunque cosa invii, non entra in Nominativo DX e nessun messaggio gli viene inviato. Le sue stazioni sono escluse ovunque operino, in base al nominativo di origine: con gli Stati Uniti esclusi, anche DL/K1ABC in Germania e K1ABC/MM in mare. Cercati mostra solo i paesi cercati e viene prima: spegnendolo, le esclusioni nascondono ciò che nascondevano. Cercati e i continenti nascondono soltanto, e guardano da dove opera la stazione: il sequenziatore non avvia nulla con una stazione nascosta da loro, un QSO in corso continua, e quella stazione si può ancora chiamare a mano. Nascondono anche un decodificato il cui paese non si può stabilire: testo libero o un nominativo <...> non risolto.',
    find_country: 'Scrivete per trovare un paese…',
    show_all: 'Tutti', show_excluded: 'Esclusi: %1', show_wanted: 'Cercati: %1',
    untick_shown: 'Togli la spunta ai mostrati',
    col_exclude: 'Escludi', col_hunt: 'Cercato', col_country: 'Paese',
    exclude_country: 'Escludi: %1', hunt_country: 'Cercato: %1',
    not_in_cty: '%1 — non è in cty.dat',
    no_cty: "Non c'è cty.dat, quindi non ci sono paesi da spuntare e il filtro non può distinguerli.",
    hunt_empty: 'Cercati non fa nulla finché non si spunta un paese.',
    quick_exclude: 'Escludi (%1)',
    quick_exclude_tip: 'Nascondi i paesi esclusi e non collegarli mai. Le liste sono in Impostazioni, Filtro paesi.',
    quick_hunt: 'Cercati (%1)',
    quick_hunt_tip: 'Mostra solo i paesi cercati. Spento, lascia le esclusioni come sono.',
    quick_continents: 'Continenti:',
    quick_continents_tip: 'Mostra solo i continenti premuti; se nessuno è premuto, tutti.',
    site_tab: 'Sito dei diplomi', callbook_tab: 'Callbook', automation_tab: 'Automazione', site_enabled: 'Invia i QSO a log a uahamaward.com',
    websocket_port: 'Porta WebSocket:',
    language_tab: 'Lingua', language: "Lingua dell'interfaccia:",
    off: 'disattivato',
    qrz_user: 'Utente QRZ.com:', password: 'Password:',
    config_dir: 'Impostazioni, log e cty.dat sono in %1',
    receiving: 'Ricevendo', playback: 'Riproduzione delle registrazioni', monitor_off: 'Non in ascolto',
    tx_status: 'Tx: %1', last_tx: 'Ultima Tx: %1', simulated: '(una registrazione: non esce nulla)',
    rig_none_status: 'Radio: nessuna', rig_connected: 'Radio: %1 MHz', rig_off: 'Radio: nessuna connessione',
    clipping: 'saturazione %1 %',
    filter_status: 'Filtro: %1 (%2 nascosti)',
    status_hunting: 'cercati %1', status_excluding: 'esclusi %1',
    site_connected: 'UaHam: connesso, %1 inviati', site_waiting: 'UaHam: in attesa su %1', site_unsent: ', %1 non ancora inviati',
    connected_on_port: 'connesso sulla porta %1', waiting_on_port: 'in attesa di un browser sulla porta %1',
    site_error: 'Errore: %1',
    add_qrz: 'Aggiungete un account QRZ.com in Impostazioni → Callbook per vedere chi è.',
    open_qrz: 'Apri su qrz.com', qrz_failed: 'QRZ.com: %1',
    logged: 'QSO con %1 a log', logged_simulated: 'QSO con %1 completo (una registrazione: non va a log)',
    playback_done: 'Registrazioni riprodotte',
    new_entity: 'paese nuovo', new_square: 'quadrato nuovo', worked_before: 'già collegato',
    cq_elsewhere: 'un CQ per altri', background_wave: 'trovato dopo il termine per la risposta',
    low_confidence: 'trovato dandone una parte per nota, e si adatta male al segnale',
    doubt_square: "il quadrato non è nel paese del nominativo: molto probabilmente nessuno l'ha inviato",
    doubt_no_country: "nessun paese ha questo nominativo: molto probabilmente nessuno l'ha inviato",
    doubt_hash_square: "un quadrato da un nominativo sentito solo come hash: molto probabilmente nessuno l'ha inviato",
    doubt_rover: "un rover, /R, lavora nei contest VHF, non in questa banda: molto probabilmente nessuno l'ha inviato",
    doubt_free_text: "testo libero di tredici caratteri senza spazi: molto probabilmente nessuno l'ha inviato",
    doubt_telemetry: "telemetria, che quasi mai si invia in aria: molto probabilmente nessuno l'ha inviato",
    doubt_contest: "uno scambio da contest di un nominativo non sentito altrimenti: fuori da un contest molto probabilmente nessuno l'ha inviato",
    doubt_hash_fox: "un messaggio da DXpedition di un Fox sentito solo come hash: molto probabilmente nessuno l'ha inviato",
    set_call: 'Impostate Mio nominativo e Mio locatore in Impostazioni.',
  },
  ja: {
    offline: 'プログラムに接続できません。再試行中…',
    mode: 'モード', band: 'バンド', mhz: 'MHz', hz: 'Hz',
    open_recordings: '録音を開く…', settings: '設定',
    select: '選択', select_tip: 'プログラムが動いているコンピューターのフォルダーから選びます。',
    up: '上へ', up_tip: '1つ上のフォルダー', places: '場所', look_in: '探す場所:',
    file: 'ファイル', view_menu: '表示', decode_menu: 'デコード', settings_menu: '設定…',
    delete_saved: '保存フォルダーの*.wavと*.c2をすべて削除', confirm_delete: '削除確認',
    delete_saved_ask: '"%1"のすべての*.wavと*.c2ファイルを削除していいですか?',
    delete_saved_note: '削除されるのは「保存」が作った録音だけです。ほかのファイルは残ります。',
    yes: 'はい', no: 'いいえ',
    enable_ap: 'AP使用',
    wide_graph: 'ワイドグラフ', wide_graph_tip: 'ウォーターフォールを表示',
    dark_style: 'ダークスタイルを使用',
    agcc: 'AGCc',
    agcc_tip: 'AGC補償: 各ピリオドの始めの受信機ゲインをならします。AGCがオンの受信機用です。',
    save_menu: '保存', save_none: 'なし', save_decoded: 'デコード分を保存', save_all: 'すべて保存',
    remove_after_30_days: '30日後に保存ファイルを削除',
    all_txt_one: 'ALL.TXTを分割しない', all_txt_yearly: 'ALL.TXTを年ごとに分割',
    all_txt_monthly: 'ALL.TXTを月ごとに分割', all_txt_off: 'ALL.TXTへの書き込みを停止',
    help_menu: 'ヘルプ', about: 'FT Stationについて', author_role: 'ソフトウェアエンジニア',
    disclaimer: 'FT Stationは無保証です。自己責任でご使用ください。使用によって生じたいかなる損害についても、作者は責任を負いません。',
    band_activity: 'バンド状況', rx_frequency: '受信周波数', number: '#', message: 'メッセージ',
    controls: 'コントロール', start: '開始', start_tip: 'ウォーターフォール左端の周波数',
    bins_per_pixel: 'Bin数/ピクセル', bins_per_pixel_tip: '周波数スケールの圧縮率',
    n_avg: '平均回数', n_avg_tip: '平均するFFT数(ウォーターフォールのスクロール速度を調整)',
    palette: 'パレット', palette_tip: 'ウォーターフォールパレットを選択',
    flatten: '平滑化', flatten_tip: 'デコード範囲のスペクトラムの基線を平らにします。',
    gain: 'ゲイン', gain_tip: 'ウォーターフォールゲイン', zero: 'ゼロ', zero_tip: 'ウォーターフォールゼロ',
    time_stamp: 'タイムスタンプ', time_stamp_tip: 'インターバル線の上側のタイムスタンプ位置',
    stamp_off: 'オフ', stamp_left: '左', stamp_right: '右', wf_bars: 'バー', wf_freq: '周波数',
    spec_current: '現状', spec_cumulative: '累加', spec_linear_avg: '線形平均', spec_tip: 'スペクトラム表示データを選択',
    smooth: 'スムーズ', smooth_tip: 'スペクトラム平滑化',
    spec_percent: 'スペクトラム', spec_percent_tip: 'このウィンドウにおけるスペクトラム表示占有率。',
    spec_gain: 'スペクトラムゲイン', spec_zero: 'スペクトラムゼロ',
    log_qso: 'QSOをログ',
    log_qso_tip: 'QSOをログに書き込みます。ウィンドウに内容が表示され、OKで書き込みます。',
    monitor: 'モニター', erase: '消去', enable_tx: '送信許可', halt_tx: '送信停止',
    stop: '停止', stop_tip: '受信または録音の再生を停止します。',
    tune: 'チューン', tune_tip: 'シングルトーンのオン/オフ', seconds_left: '%1 秒',
    pwr: 'Pwr', pwr_tip: '送信デジタルゲイン %1 dB',
    erase_tip: '右のウィンドウを消去。ダブルクリックで両方を消去。',
    decode: 'デコード', decode_tip: 'QSO周波数で最後に受信した信号をデコード',
    auto_cq: '自動CQ', auto_call: '自動呼出', auto_queue: '自動キュー',
    dx_call: 'DXコール', dx_grid: 'DXグリッド', reports: 'レポート', sent_rcvd: '送 %1、受 %2',
    bearing: '方位: %1   %2 km',
    lookup_tip: 'コールサインをデータベースで検索。\n右クリックでQRZ.comを検索。',
    add_tip: 'コールサインとロケータをデータベースに追加。\n右クリックでhamqth.comを検索。',
    add_to_call3: 'CALL3.TXTへ追加', call3_replace: '%1\nはすでにCALL3.TXTにあります。置き換えますか？',
    dx_call_tip: '交信相手コールサイン', dx_grid_tip: '交信相手のロケータ',
    report: 'レポート', db: 'dB',
    report_tip: 'シグナルレポート: 2500Hzバンド幅におけるSN比(dB)。',
    meter_power: 'PWR', meter_power_tip: '無線機が示す出力。最大出力に対する割合です。',
    meter_swr: 'SWR', meter_swr_tip: '無線機が示すSWR。1.5を超えると黄、2を超えると赤。',
    meter_alc: 'ALC',
    meter_alc_tip: '無線機が示すALC。FT8では振れないのが最良です。目盛りは無線機によります。多くは0～1、TS-480は0～5。',
    callers: '呼び出し局', next_caller: '次の呼び出し局', next_caller_tip: '待ち行列の先頭の局に応答',
    caller_tip: 'ダブルクリック: この局に応答',
    caller_calling: '呼出中', caller_working: '交信中', caller_postponed: '保留',
    caller_back: '再呼出', caller_back_roger: '再呼出、RR73待ち', caller_logged: 'ログ済', caller_gone: '消えた', caller_gone_tried: '応答なし、消えた',
    pounce: '待ち伏せ',
    cq_only: 'CQのみ', cq_only_tip: 'CQメッセージのみ。',
    cq_73: 'CQ/73', cq_73_tip: 'CQか73のメッセージのみ。',
    pounce_tip: 'これを選び、DXコール欄にコールサインを入れると、その局のCQか73が聞こえ次第呼び出します。送信許可がオンになるまでは何も送信しません。',
    hold_tx: '送信周波数固定', tx_first: 'Tx 偶数/1st',
    hound_button_tip: 'FT8のHoundモードをオン/オフ。',
    rx_all_freqs: '全周波数を受信', rx_all_freqs_tip: '1000 Hzより上で呼ぶほかのHoundもデコードします',
    hound: 'Hound', hound_tip: 'FT8 DXペディションモード:  DXを呼ぶHound オペレータ。',
    hound_watchdog_label: 'HWD:%1m', special_activity: 'スペシャル運用',
    call_info: '相手局情報',
    heard_by_tab: '受信報告', heard_by_ask: 'PSK Reporterに問い合わせ',
    heard_by_ask_tip: '送信中は5分ごと、終了後は10分間、あなたのコールサインを受信した局をpskreporter.infoに問い合わせます。送るのはコールサインだけです。電波で応答した局は、これがなくてもここに表示されます。',
    heard_by_setting: '自局を受信した局をPSK Reporterに問い合わせ（タブ「受信報告」）', heard_by_asked: '%1 UTCに問い合わせ',
    heard_by_none: 'この30分間はありません。電波で応答した局と、チェックを入れた場合はPSK Reporterの報告がここに表示されます。',
    heard_by_summary: 'この30分間の局: %1、国: %2', heard_by_farthest: '、最遠 %1、%2 km',
    heard_balance: '相手での自局の信号は、自局での相手の信号に対し %1 dB（中央値、局数: %2）',
    heard_weak: '相手での自局の信号は、自局での相手の信号より %1 dB弱い（中央値、局数: %2）。出力が同程度なら、オーディオレベルとALC、アンテナとSWRを確認してください。',
    heard_by_columns: 'UTC|コールサイン|国|グリッド|km|dB|バンド|Tx Hz|経由', heard_by_air: '電波',
    ignore_tab: '無視', ignored_stations: '無視する局',
    ignored_tip: '自動無視または手入力でこのリストに入ったコールサインは、自局を呼ばない限りバンド状況に表示されず、自動機能は応答も呼び出しもしません。1行に1つ。',
    auto_ignore: '自動無視',
    auto_ignore_tip: '自動呼出で局を呼んでいる間に送信ウオッチドッグが切れると、その局を無視リストに加えます。',
    add_station: '局を追加', add_station_tip: '現在のDXコールを無視する局のリストに追加。',
    add_to_perm_ignore: '常に無視',
    add_to_perm_ignore_tip: '現在の無視リストを設定の永久リストに加えます（追加のみ、削除はしません）。',
    clear: 'クリア', clear_ignore_tip: '無視する局のリストを空にします。永久リストの分だけが残ります。',
    ignore_station: 'この局を無視', ignore_station_tip: '局を一時的な無視リストに追加。',
    others_tab: 'その他', mode_switching: 'モード切替', smart_mode_switching: 'スマートモード切替',
    mode_switching_smart_tip: '呼ぶ相手がいないまま指定ピリオド数だけ自動呼出、次に応答がないまま指定回数だけ自動CQ、これを繰り返します。\n\n左クリックでモード切替をオン/オフ。\n右クリックでスマートモード切替を有効化。\nスマートモードは自動呼出の間は送信周波数固定を解除し、最初の自動CQの前に空き周波数を探します。',
    mode_now: '今すぐ切替', mode_now_tip: '自動CQから自動呼出へ直ちに切り替えます。',
    free_freq_auto: '自動', free_freq_tip: 'バンドの状況を分析して送信周波数を自動で設定します。',
    free_freq_after: 'バンド/モードの自動変更後に空き周波数を探す', free_freq_wide: '広い (200-3000)', free_freq_narrow: '狭い (500-2000)',
    free_freq_follow: '静かな周波数で送信を続ける', free_freq_follow_tip: '送信許可中でQSOがないとき、現在の周波数が10 dB大きくなったら、自局の30秒側のウォーターフォールで最も静かな所へ送信周波数を移します。「送信周波数固定」のときは移しません。「自動」もその30秒側のウォーターフォールを見ます。',
    free_freq_hint: 'クリックで今一度だけ選び、結果と理由をステータスバーに表示します。右クリックで「静かな周波数で送信を続ける」をオン/オフ。オンの間ボタンは緑で、送信許可中でQSOがないとき、最も静かな所より10 dB大きくなると送信周波数が自動で移ります。',
    free_moved_waterfall: '%1: 送信を %2 から %3 Hzへ、自局の30秒側のウォーターフォールで最も静かな所',
    free_stays_waterfall: '%1: 送信は %2 Hzのまま、自局の30秒側に明らかに静かな所はありません',
    free_moved_decodes: '%1: 送信を %2 から %3 Hzへ、デコードから離れた所（自局の30秒側は未受信）',
    free_stays_decodes: '%1: 送信は %2 Hzのまま、近くにデコードなし（自局の30秒側は未受信）',
    free_none: '%1: %2～%3 Hzに空き送信周波数がありません',
    filtering: 'フィルター',
    filtering_tip: 'タブ「フィルター」「プリフィックス」と、タブ「その他」の最小信号で除いた局を、バンド状況と自動呼出から外します。自局を呼ぶ局と交信中の局は常に表示します。',
    alerts_tab: 'アラート', enable_alerts: 'オーディオアラートをオン',
    enable_alerts_tip: 'オーディオアラートをオン/オフ。既定のオーディオデバイスで鳴ります。無線機への出力がそのデバイスの間は鳴りません。',
    audio_alerts: 'オーディオアラート',
    alert_continent: '新大陸', alert_continent_band: 'バンドで新大陸', alert_dxcc: '新DXCC', alert_dxcc_band: 'バンドで新DXCC',
    alert_cq_zone: '新CQゾーン', alert_cq_zone_band: 'バンドで新CQゾーン', alert_itu_zone: '新ITUゾーン', alert_itu_zone_band: 'バンドで新ITUゾーン',
    alert_grid: '新グリッド', alert_grid_band: 'バンドで新グリッド', alert_my_call: '自局コールサイン',
    alert_wanted: '希望するコールサイン、グリッド、プリフィックス、指定呼出', alert_dx_call: 'メッセージ内のDXコールまたはDXグリッド', alert_cq: 'CQを含むメッセージ',
    alert_wanted_tip: '希望するコールサイン、グリッド、プリフィックス、指定呼出。「オレンジにハイライト」と「青くハイライト」の項目を使います。',
    test_alerts: 'テスト', test_alerts_tip: 'アラート音をテスト。',
    alert_note_1: 'オーディオアラートは既定のオーディオデバイス（通常はPCのスピーカー）で鳴ります。',
    alert_note_2: '無線機を「既定のデバイス」につながないでください。ft-stationは無線機への出力デバイスではアラートを鳴らしません。',
    alert_note_3: 'どのメッセージでアラートが鳴ったか分かるように、「色」タブを適切に設定してください。',
    alert_note_4: '「希望するコールサイン、グリッド、プリフィックス、指定呼出」は「オレンジにハイライト」と「青くハイライト」の項目を使います。',
    alert_note_page: 'プログラムとは別のコンピューターでこのページを開いている間は、このページでも鳴ります。',
    new_alerts_tip: 'CQを出している局が選択に一致すると、音が鳴り、局の情報がアラートログに加わります。',
    custom_alerts: 'カスタムアラート',
    custom_alerts_tip: 'アラートの独自の条件をここに書けます。\nカンマで区切った文字列を、CQを出している局と照合します。\nプリフィックス、サフィックス、コールサイン全体が使えます。\n例: SP,SQ,HF,SQ9FVE,FVE',
    alerts_log: 'アラートログ', alerts_log_tip: 'これまでのアラートをすべて表示します。',
    prefixes_tab: 'プリフィックス', new_on_band: 'バンドで新', new_any: '新',
    new_on_band_tip: 'バンド状況に、そのバンドで新しいコールサイン/DXCC/大陸…の局だけを表示します',
    new_any_tip: 'バンド状況に、新しいコールサイン/DXCC/大陸…の局だけを表示します',
    news_call: 'コールサイン', news_dxcc: 'DXCC', news_continent: '大陸', news_grid: 'グリッド', news_cq_zone: 'CQゾーン', news_itu_zone: 'ITUゾーン',
    min_signal: '最小信号', min_signal_tip: 'これより強い局だけを表示します。-30でオフ。',
    prefix_filter: 'プリフィックスフィルター:',
    prefix_filter_tip: 'プリフィックスフィルターの動作\n- オフ: フィルターなし\n- 除外: リストのプリフィックスを除外\n- 含める: リストのプリフィックスだけ',
    mode_off: 'オフ', mode_include: '含める', mode_exclude: '除外', mode_show_only: 'これだけ表示', mode_prefer: '優先',
    prefix_lines: 'バンド別プリフィックス:',
    prefix_lines_tip: "バンド状況に含める、または除外するプリフィックスとDXCCのリスト。\nプリフィックスか、'+' を付けた英語のDXCC名が使えます。\n1行に1バンド分を書きます。\n例:\n80m:SP,GB,DE\n40m:+poland,+england,+germany",
    cq_dx_from: 'CQ DXを無視する大陸:', cq_dx_from_tip: '自局の大陸からCQ DXを出している局を無視します。',
    cq_targets: 'CQの宛先',
    cq_targets_tip: 'CQ EU、CQ SPなど、特定のCQの宛先を含めたり除外したりできます。\n「これだけ表示」では、宛先が一致する局だけを表示します。\n「優先」では、一致する宛先をほかのデコードより優先します。',
    cq_target_list_tip: 'CQの宛先をカンマ区切りで。\n例: NA,AS,JA,TEST,VK',
    filter_callers: '自局を呼ぶ局にもフィルターを適用',
    filter_callers_tip: 'CQへの応答局がフィルターを通るか調べます。\n通らなければ、自動では応答しません。',
    auto_call_turn: '自動呼出 #', auto_cq_turn: '自動CQ #',
    alternate: '自動CQで偶数/奇数を交互に',
    alternate_tip: 'モード切替がオンのとき、自動CQの各サイクルの始めに送信の偶数/奇数を入れ替えます。',
    treat_73: '73をCQとして扱う',
    treat_73_tip: '「CQのみ」のとき、73/RR73を送る局も含めます。自動呼出はCQと同じように呼びます。',
    priority: '優先順位:',
    priority_tip: '自動呼出が最初に呼ぶ局。新しい国を優先: 新しい国、新しいグリッド、より遠い局、より強い局の順。最後のデコード: 最後にデコードした局。信号強度: 最も強い局。距離: 最も遠い局。',
    new_country_first: '新しい国を優先', last_decoded: '最後のデコード',
    strongest: '信号強度', farthest: '距離',
    mode_switch_label: 'MS %1/%2',
    ignore_list: '無視リスト', permanent_ignore: '永久無視リスト:',
    permanent_ignore_tip: 'これらのコールサインは、起動時、「クリア」時、およびここに追加した時に無視リストへ入ります。',
    reset_interval: 'リストのリセット間隔、分:',
    generate: '標準メッセージ生成', generate_tip: '最短QSO用メッセージを生成',
    next: '次', next_tip: '次の送信メッセージを待ち行列に追加', next_tx: '次 %1',
    send_next_tip: 'このメッセージを次回送信する',
    now: '今', now_tip: '直ちにこの送信メッセージに切り替え',
    free_text_tip: 'フリーテキスト（最大13文字）を入力するか、\n一覧からマクロを選んでください。\nENTERで現在のテキストを一覧に追加します。\n一覧は設定 (F2) で編集できます。',
    tx1_double_tip: 'ダブルクリックで、QSO開始時にTx1を使うかどうかを切り替え',
    tx4_double_tip: 'ダブルクリックでTx4のRRRとRR73を切り替え\nRR73は、再送が不要と十分に見込める場合だけ使ってください',
    tx5_double_tip: 'ダブルクリックで標準の73メッセージに戻す',
    tx5_right_tip: '右クリックでTx5のフリーテキストを保持',
    tx_macros: 'Txマクロ', tx_macros_tip: 'フリーテキストメッセージ設定', new_macro: '新しいマクロ',
    tx5_macros: 'Tx5マクロ',
    add: '追加', delete: '削除',
    country_filter: '国フィルター:', decodes_hidden: '隠したデコード:',
    qsos_sent: '送信したQSO:', reset_counters: 'カウンターをリセット', lookup: '検索', qrz_lookup: 'QRZ.comで検索',
    open_hint: 'プログラムが動いているコンピューターにある、WSJT-Xの「すべて保存」のフォルダー、または1つの.wavファイル。',
    realtime: '実際の電波と同じ速さで、ウォーターフォールも表示',
    cancel: 'キャンセル', play: '再生', ok: 'OK',
    log_confirm: 'OKをクリックしてQSOを確認:',
    log_call: 'コールサイン', log_start: '開始', log_end: '終了',
    log_time_tip: 'UTC: 日/月/年 時:分:秒',
    log_freq_tip: '送信した周波数、MHz',
    rpt_sent: '送信レポート', rpt_rcvd: '受信レポート', log_grid: 'グリッド', log_name: '名前',
    tx_power: '送信電力', retain: '残す', comments: 'コメント', log_pick: 'QSO',
    log_no_call: '警告: DXコールが空です。',
    log_bad_time: '%1: 日/月/年 時:分:秒、UTC。',
    log_bad_freq: 'バンド: 送信した周波数、MHz単位。',
    log_bad_grid: 'グリッド: 4文字か6文字、または空欄。',
    log_logged: '%1 はすでにログにあります。OKでもう一度書き込みます。',
    log_logged_waiting: '%1 はすでにログにあり、サイトのページが接続し次第送られます。OKでもう一度書き込みます。',
    log_complete: '交換は完了: 双方のレポートが届きました。',
    log_no_report: '交換は未完了: 相手のレポートが届いていません。',
    log_not_sent: '交換は未完了: 自局のレポートを送っていません。',
    log_not_acked: '交換は未完了: 相手が自局のレポートを確認していません。',
    log_not_rogered: '交換は未完了: 自局が相手のレポートを確認していません。',
    general: '一般', station_details: '局の詳細', my_call: '自局コールサイン:', my_grid: '自局のグリッドロケーター:',
    display: '表示', blank_line: 'デコードシーケンスの間に区切りを入れる',
    blank_line_tip: 'バンド状況ウィンドウでデコードシーケンスの間に区切り線を表示。',
    blank_line_time: '空白行をタイムスタンプ付きで表示',
    blank_line_time_tip: 'デコード期間を分ける線をタイムスタンプ入りで表示。',
    principal_prefix: '国名の代わりに主プリフィックスを表示',
    behavior: '動作', rr73: 'RRRの代わりにRR73',
    tx_qsy_allowed: '送信中の送信周波数変更を許可',
    tx_qsy_allowed_tip: '送信中にCATコマンドを処理できない無線機があります。スプリット運用では、このオプションを外す必要があるかもしれません。',
    quick_call: 'コールサインのダブルクリックで送信許可', quick_call_tip: '自動送信モード。',
    clock_group: '時計',
    clock_sync: 'タイムサーバー (SNTP) で時刻を合わせる',
    clock_sync_tip: 'FT8とFT4では時計のUTCとのずれが1秒以内でなければなりません。プログラムは15分ごとにサーバーへ問い合わせ、ピリオド、送信、ログに自前の時刻を使います。コンピューターの時計は変えないので、管理者権限は不要です。',
    time_servers: 'タイムサーバー:',
    time_servers_tip: 'NTPサーバー名。ポートが123でなければ :ポート を付け、複数は空白で区切ります。最も速く応答したものを使います。',
    clock_label: '時計 %1 秒', clock_tip: '%1 によるUTC: コンピューターの時計との差 %2 秒',
    clock_asking: '時計: 問い合わせ中', clock_no_server: '時計: サーバーなし',
    tx_watchdog: '送信ウオッチドッグ、分:', watchdog_off: '0でオフ',
    watchdog_label: 'WD:%1m', runaway: '送信自動停止機能',
    tune_watchdog: 'チューンウオッチドッグ、秒:',
    audio: 'オーディオ', soundcard: 'サウンドカード', input: '入力:', output: '出力:', channel: 'チャンネル:',
    mono: 'モノラル', left: '左', right: '右', tx_level: '送信レベル、dB:',
    system_default: 'システムの既定',
    save_directory: '保存フォルダー', location: '場所:',
    radio: '無線機', rig: '無線機:', rig_none: 'なし', cat_control: 'CAT制御',
    host: 'ホスト:', port: 'ポート:', rig_mode_none: 'そのまま',
    split_operation: 'スプリット運用', split_none: 'なし', split_none_tip: 'スプリットを使わない（非推奨）。',
    split_rig: '無線機', split_rig_tip: 'スプリットではVFO AとVFO Bを使用 (多くのリグで可能、ただし両VFOを使う)。',
    split_fake_it: '擬似スプリット',
    split_fake_it_tip: 'スプリット運用では VFO A のみを使用します（送信中にプログラムが一時的に無線機の周波数を変更します）。',
    rig_data: '無線機データ', pwr_and_swr: 'リグのPWRとSWRを表示',
    pwr_and_swr_tip: '送信中の無線機のPWRとSWRを読み取って表示します。無線機が対応していればALCも。読み取れないものは表示しません。',
    halt_swr: 'SWR > 2.5で送信停止', halt_swr_tip: 'SWRが2.5を超えたら直ちに送信を止めます。',
    poll_interval: 'ポーリング間隔:', poll_suffix: '秒',
    poll_interval_tip: '無線機の状態を調べる間隔。長くすると、無線機側の変更に気付くのが遅くなります。',
    serial_port: 'シリアルポート:', serial_port_tip: 'CAT制御用シリアルポート。',
    network_server: 'ネットワークサーバ:',
    network_server_tip: 'ネットワークサービスのホスト名とポート（省略可）。\n空欄ならこのコンピューターの既定値を使います。\n書式:\n\tホスト名:ポート\n\tIPv4アドレス:ポート\n\t[IPv6アドレス]:ポート',
    usb_device: 'USBデバイス:',
    usb_device_tip: 'デバイスの識別（省略可）。\n空欄なら無線機の既定値を使います。\n書式:\n\t[VID[:PID[:VENDOR[:PRODUCT]]]]',
    serial_port_parameters: 'シリアルポートパラメーター', baud_rate: 'ボーレート:',
    baud_rate_tip: 'シリアルポートの速度（無線機と同じでなければなりません）。',
    data_bits: 'データビット', data_bits_tip: 'CATインターフェイスのデータビット数（通常は8ビット）。',
    default_value: 'デフォルト', seven: '7', eight: '8',
    stop_bits: 'ストップビット', stop_bits_tip: '無線機のCATインターフェイスのストップビット数（無線機の説明書を参照）。',
    one: '1', two: '2',
    handshake: 'ハンドシェイク', handshake_tip: 'このコンピューターと無線機のCATインターフェイス間のフロー制御（通常は「なし」、「ハードウェア」が必要な機種もあります）。',
    handshake_none: 'なし', hardware: 'ハードウェア',
    force_control_lines: '制御信号を強制設定', force_control_lines_tip: 'CATポートの制御線の特別な設定。',
    high: 'High', low: 'Low',
    test_cat: 'CATをテスト',
    test_cat_tip: 'この設定で無線機に接続してみます。成功するとボタンが緑に、問題があると赤になります。',
    test_ptt: 'PTTテスト',
    test_ptt_tip: '送信機を動作させてみます。\nもう一度クリックすると止まります。この時は音声が\n出ていないので、通常は電力は出ません。\n無線機やインターフェイスの送信表示が\n正しいか確認してください。',
    ptt_method: 'PTT方式',
    vox_tip: 'PTTを使わず、無線機のVOXで送信します。無線機用インターフェイスがない場合に使います。',
    dtr_tip: 'RS-232のDTR制御線で無線機のPTTを切り替えます。線をつなぐハードウェアが必要です。市販のインターフェイスにもこの方式のものがあります。CATのシリアルポートのDTR線か、別のシリアルポートのDTR線が使えます。',
    cat_tip: 'CATコマンドによるPTTに対応した無線機があります。\nお使いの無線機が対応していて、ほかにPTT用の\nインターフェイスがない場合に使います。',
    rts_tip: 'RS-232のRTS制御線で無線機のPTTを切り替えます。線をつなぐハードウェアが必要です。市販のインターフェイスにもこの方式のものがあります。CATのシリアルポートのRTS線か、別のシリアルポートのRTS線が使えます。ハードウェアフロー制御を使うCATのシリアルポートでは選べません。',
    ptt_port_tip: 'PTT制御に使うRS-232シリアルポート。上でDTRかRTSを選んだときに使えます。CAT制御と同じポートでも構いません。',
    the_cat_port: 'CATポート',
    audio_source: '送信オーディオ入力',
    audio_source_tip: 'CATコマンドで入力コネクタを選択できる無線機があります.\nその場合、この設定でどの入力コネクタを使うか指定できます.\n後ろのコネクタかデータ端子を使うことをお勧めします。',
    hamlib_library: 'Hamlibライブラリ:',
    hamlib_library_tip: 'Hamlibライブラリの場所。空欄なら「Hamlib更新」が入れたもの、なければシステムのものを使います。WSJT-Xのものも使えます（Windowsではbinフォルダーのlibhamlib-4.dll）。',
    hamlib_missing: 'Hamlibライブラリなし (%1): Hamlib NET rigctlとVOXのみ。',
    hamlib_missing_omnirig: 'Hamlibライブラリなし (%1): Hamlib NET rigctl、OmniRig、VOXのみ。',
    in_use: '使用中:',
    update_hamlib: 'Hamlib更新',
    update_hamlib_tip: 'このプログラムで試験済みのHamlib %1 をHamlibの公式リリースからダウンロードし、SHA256で確認します。Hamlibライブラリ欄が空なら、次回の起動から使います。今のライブラリはそのまま残ります。',
    revert_update: '更新を戻す',
    revert_update_tip: '次回の起動から、更新前のライブラリに戻します。',
    backed_up: 'バックアップ:',
    backed_up_none: 'なし',
    downloading: 'ダウンロード中…',
    after_restart: '次回の起動から使います。',
    colors: '色', decode_highlighting: 'デコードのハイライト',
    kind_cq: 'CQを含むメッセージ', kind_my_call: '自局コールを含むメッセージ', kind_tx: '送信メッセージ',
    kind_dxcc: '新DXCC', kind_dxcc_band: 'バンドで新DXCC',
    kind_grid: '新グリッド', kind_grid_band: 'バンドで新グリッド',
    kind_call: '新コールサイン', kind_call_band: 'バンドで新コールサイン',
    kind_continent: '新大陸', kind_continent_band: 'バンドで新大陸',
    kind_cq_zone: '新CQゾーン', kind_cq_zone_band: 'バンドで新CQゾーン',
    kind_itu_zone: '新ITUゾーン', kind_itu_zone_band: 'バンドで新ITUゾーン',
    fg_unset: '文字色指定なし', bg_unset: '背景色指定なし',
    highlighting_tip: 'チェックボックスでオン/オフし、項目の右クリックで文字色や背景色の変更、解除、既定値への復元ができます。ドラッグで優先順位を変えられ、上ほど優先されます。\n\n文字色と背景色はそれぞれ指定なしにできます。指定なしなら、その種類は色を付けず、優先度の低い項目の色が使われます。',
    foreground_color: '文字色 ...', unset_foreground: '文字色指定を解除',
    background_color: '背景色 ...', unset_background: '背景色の指定を解除',
    reset_item: 'このアイテムをデフォルトへ戻す',
    reset_1: 'ハイライトを既定1に戻す', reset_2: 'ハイライトを既定2に戻す',
    reset_tip: '上のすべてのハイライト項目を、既定の値と優先順位に戻します。',
    rescan_log: 'ADIFログを再読み込み', rescan_log_tip: '交信済み情報のためにADIFログを読み直します',
    by_mode: 'モードハイライト', by_mode_tip: 'チェックすると、新しいDXCC、グリッド、コールサインをモード別に示します。',
    only_fields: 'グリッドのフィールドのみ対象', only_fields_tip: 'チェックすると、グリッドのハイライトを未交信のフィールドだけに適用します',
    wae: 'WAEの特別エンティティを含む', also_73: '73かRR73を含むメッセージもハイライト',
    highlight_orange: 'オレンジにハイライト:', highlight_blue: '青くハイライト:',
    highlight_orange_tip: 'コールサインやグリッドをオレンジの背景で示します。カンマで区切り、各コールサインの後にもカンマが必要です。\n2～3文字のプリフィックスはセミコロンで終え (SP;)、CQの宛先はカンマで挟みます (,EU,)。',
    highlight_blue_tip: 'コールサインやグリッドを青の背景で示します。カンマで区切り、各コールサインの後にもカンマが必要です。\n2～3文字のプリフィックスはセミコロンで終え (SP;)、CQの宛先はカンマで挟みます (,EU,)。',
    advanced: '詳細', decoding: 'デコード', depth: '高速フェーズ:', preset: 'バックグラウンド:',
    fast: '高速', normal: '標準', deep: 'ディープ',
    economy: '省電力', recommended: '推奨', maximum: '最大',
    band_from: '下限、Hz:', band_to: '上限、Hz:',
    reporting: 'レポート送信', network_services: 'ネットワークサービス',
    psk: 'PSK Reporterへの報告をオン', antenna: 'アンテナ:',
    udp_group: 'UDPサーバー', udp_server: 'UDPサーバー:', udp_port: 'UDPサーバーのポート番号:',
    accept_udp: 'UDP要求を受け付ける',
    secondary_udp: '第2 UDPサーバー', adif_broadcast_enabled: 'ADIFログ情報をブロードキャスト',
    server_name: 'サーバー名またはIPアドレス:', server_port: 'サーバーのポート番号:',
    web_group: 'Webインターフェイス', web_lan: 'このページをローカルネットワークに公開',
    web_lan_hint: 'オンの間、ほかの機器用のアドレスがステータス行に表示されます。ページを開いた人は、送信も含めて局を操作できます。',
    web_lan_tip: 'オフ: ページはこのコンピューターだけに提供されます。オン: ローカルネットワークの機器にも、このコンピューターのアドレスと同じポートで提供します。--listen付きで起動した場合は指定されたアドレスが使われ、この設定は影響しません。ウィンドウ版は、これがオンの間だけページを提供します。',
    web_names: 'ネットワークでの名前:',
    web_names_tip: 'このコンピューターのアドレス以外でページを開ける名前。たとえばネットワークのプロキシが付けた名前 (ft.lan)。複数は空白で区切ります。ここにない名前では開けないので、インターネットのサイトが独自の名前で局に届くことはありません。',
    filter_tab: '国フィルター', country_filter_group: '国フィルター',
    filter_exclude: '除外: 除外した国を隠し、決して交信しない',
    filter_hunt: '希望: 希望する国だけを表示',
    filter_continents: '次の大陸のみ:',
    continents: ['アフリカ', '南極', 'アジア', 'ヨーロッパ', '北米', 'オセアニア', '南米'],
    filter_explained: '文字列の一致ではなくDXCCエンティティで判断します。1つの国が入るリストは1つだけです。除外した国はバンド状況と受信周波数に表示されず、UDPでほかのプログラムにも渡らず、交信もしません。何を送ってきても自動シーケンスは応答せず、DXコールにも入らず、メッセージも送りません。除外は運用地にかかわらず本来のコールサインで判断します。米国を除外すると、ドイツのDL/K1ABCも海上のK1ABC/MMも除外されます。「希望」は希望する国だけを表示し、除外より先に働きます。オフにすると、除外は元どおりに隠します。「希望」と大陸は表示を隠すだけで、運用地で判断します。隠された局とは自動シーケンスが交信を始めませんが、進行中のQSOは続き、手動で呼ぶこともできます。国が分からないデコード（フリーテキスト、未解決の <...>）も隠します。',
    find_country: '国を検索…',
    show_all: 'すべて', show_excluded: '除外: %1', show_wanted: '希望: %1',
    untick_shown: '表示中のチェックを外す',
    col_exclude: '除外', col_hunt: '希望', col_country: '国',
    exclude_country: '除外: %1', hunt_country: '希望: %1',
    not_in_cty: '%1 — cty.datにありません',
    no_cty: 'cty.datがないため、選べる国がなく、フィルターは国を区別できません。',
    hunt_empty: '国を選ぶまで「希望」は何もしません。',
    quick_exclude: '除外 (%1)',
    quick_exclude_tip: '除外した国を隠し、決して交信しません。リストは設定の「国フィルター」にあります。',
    quick_hunt: '希望 (%1)',
    quick_hunt_tip: '希望する国だけを表示します。オフにしても除外はそのままです。',
    quick_continents: '大陸:',
    quick_continents_tip: '押した大陸だけを表示します。何も押さなければすべて。',
    site_tab: 'アワードサイト', callbook_tab: 'コールブック', automation_tab: '自動化', site_enabled: 'ログしたQSOをuahamaward.comへ送る',
    websocket_port: 'WebSocketポート:',
    language_tab: '言語', language: '表示言語:',
    off: 'オフ',
    qrz_user: 'QRZ.comユーザー名:', password: 'パスワード:',
    config_dir: '設定、ログ、cty.datの場所: %1',
    receiving: '受信中', playback: '録音を再生中', monitor_off: '受信していません',
    tx_status: '送信: %1', last_tx: '最終送信: %1', simulated: '（録音: 何も送信しません）',
    rig_none_status: '無線機: なし', rig_connected: '無線機: %1 MHz', rig_off: '無線機: 未接続',
    clipping: 'クリップ %1 %',
    filter_status: 'フィルター: %1（%2 件を非表示）',
    status_hunting: '希望 %1', status_excluding: '除外 %1',
    site_connected: 'UaHam: 接続済み、%1 件送信', site_waiting: 'UaHam: %1 で待機中', site_unsent: '、%1 件未送信',
    connected_on_port: 'ポート %1 で接続済み', waiting_on_port: 'ポート %1 でブラウザーを待機中',
    site_error: 'エラー: %1',
    add_qrz: '相手を表示するには、設定 → コールブックでQRZ.comのアカウントを追加してください。',
    open_qrz: 'qrz.comで開く', qrz_failed: 'QRZ.com: %1',
    logged: '%1 とのQSOをログしました', logged_simulated: '%1 とのQSO完了（録音: ログしません）',
    playback_done: '録音の再生が終わりました',
    new_entity: '新しい国', new_square: '新しいグリッド', worked_before: '交信済み',
    cq_elsewhere: 'ほかの局へのCQ', background_wave: '応答の締め切り後に見つかりました',
    low_confidence: '一部を既知として見つけたもので、信号との一致は弱い',
    doubt_square: 'グリッドがコールサインの国にありません。おそらく誰も送信していません',
    doubt_no_country: 'このコールサインの国はありません。おそらく誰も送信していません',
    doubt_hash_square: 'ハッシュでしか聞こえていないコールサインのグリッド。おそらく誰も送信していません',
    doubt_rover: 'ローバー (/R) はVHFコンテスト用で、このバンドでは使いません。おそらく誰も送信していません',
    doubt_free_text: '空白のない13文字のフリーテキスト。おそらく誰も送信していません',
    doubt_telemetry: 'テレメトリーが電波に出ることはほとんどありません。おそらく誰も送信していません',
    doubt_contest: 'ほかで聞こえていないコールサインのコンテスト用交換。コンテスト以外では、おそらく誰も送信していません',
    doubt_hash_fox: 'ハッシュでしか聞こえていないFoxのDXペディション用メッセージ。おそらく誰も送信していません',
    set_call: '設定で自局コールサインと自局のグリッドロケーターを入力してください。',
  },
  de: {
    offline: 'Keine Verbindung zum Programm. Neuer Versuch…',
    mode: 'Modus', band: 'Band', mhz: 'MHz', hz: 'Hz',
    open_recordings: 'Aufnahmen öffnen…', settings: 'Einstellungen',
    select: 'Auswählen', select_tip: 'In den Ordnern des Rechners auswählen, auf dem das Programm läuft.',
    up: 'Aufwärts', up_tip: 'Der übergeordnete Ordner', places: 'Orte', look_in: 'Suchen in:',
    file: 'Datei', view_menu: 'Ansicht', decode_menu: 'Dekodieren', settings_menu: 'Einstellungen…',
    delete_saved: 'Alle *.wav- und *.c2-Dateien im Speicherordner löschen', confirm_delete: 'Löschen bestätigen',
    delete_saved_ask: 'Wirklich alle *.wav- und *.c2-Dateien in "%1" löschen?',
    delete_saved_note: 'Gelöscht werden nur Aufnahmen, die "Speichern" angelegt hat: andere Dateien bleiben.',
    yes: 'Ja', no: 'Nein',
    enable_ap: 'AP aktivieren',
    wide_graph: 'Wide Graph', wide_graph_tip: 'Zeigt den Wasserfall',
    dark_style: 'Dunkles Design',
    agcc: 'AGCc',
    agcc_tip: 'AGC-Ausgleich: gleicht die Verstärkung des Empfängers am Anfang jeder Periode aus. Für Empfänger mit eingeschalteter AGC.',
    save_menu: 'Speichern', save_none: 'Keine', save_decoded: 'Dekodierte speichern', save_all: 'Alles speichern',
    remove_after_30_days: 'Gespeicherte Dateien nach 30 Tagen löschen',
    all_txt_one: 'ALL.TXT nicht aufteilen', all_txt_yearly: 'ALL.TXT jährlich aufteilen',
    all_txt_monthly: 'ALL.TXT monatlich aufteilen', all_txt_off: 'ALL.TXT nicht schreiben',
    help_menu: 'Hilfe', about: 'Über FT Station', author_role: 'Softwareentwickler',
    disclaimer: 'FT Station wird ohne jede Gewährleistung bereitgestellt. Die Nutzung erfolgt auf eigene Gefahr: der Autor haftet nicht für Schäden, die daraus entstehen.',
    band_activity: 'Bandaktivität', rx_frequency: 'Rx-Frequenz', number: '#', message: 'Nachricht',
    controls: 'Regler', start: 'Start', start_tip: 'Frequenz am linken Rand des Wasserfalls',
    bins_per_pixel: 'Bins/Pixel', bins_per_pixel_tip: 'Kompressionsfaktor der Frequenzskala',
    n_avg: 'N Mittel', n_avg_tip: 'Anzahl der gemittelten FFTs (bestimmt das Tempo des Wasserfalls)',
    palette: 'Palette', palette_tip: 'Farbpalette des Wasserfalls wählen',
    flatten: 'Glätten', flatten_tip: 'Glättet die Grundlinie des Spektrums über das dekodierte Band.',
    gain: 'Verstärkung', gain_tip: 'Verstärkung des Wasserfalls', zero: 'Nullpunkt', zero_tip: 'Nullpunkt des Wasserfalls',
    time_stamp: 'Zeitstempel', time_stamp_tip: 'Lage des Zeitstempels über jeder Intervalllinie',
    stamp_off: 'Aus', stamp_left: 'Links', stamp_right: 'Rechts', wf_bars: 'Balken', wf_freq: 'Freq',
    spec_current: 'Aktuell', spec_cumulative: 'Kumulativ', spec_linear_avg: 'Lin. Mittel', spec_tip: 'Daten für die Spektrumanzeige wählen',
    smooth: 'Mitteln', smooth_tip: 'Glättung des linear gemittelten Spektrums',
    spec_percent: 'Spek', spec_percent_tip: 'Anteil des Spektrums an diesem Fenster einstellen.',
    spec_gain: 'Verstärkung des Spektrums', spec_zero: 'Nullpunkt des Spektrums',
    log_qso: 'QSO loggen',
    log_qso_tip: 'Schreibt ein QSO ins Log: das Fenster zeigt, was eingetragen wird, und OK schreibt es.',
    monitor: 'Monitor', erase: 'Löschen', enable_tx: 'Tx freigeben', halt_tx: 'Tx stoppen',
    stop: 'Stopp', stop_tip: 'Empfang oder Wiedergabe der Aufnahmen beenden.',
    tune: 'Abstimmen', tune_tip: 'Reinen Tx-Ton ein-/ausschalten', seconds_left: '%1 s',
    pwr: 'Pwr', pwr_tip: 'Digitale Sendeverstärkung %1 dB',
    erase_tip: 'Rechtes Fenster löschen. Doppelklick löscht beide Fenster.',
    decode: 'Dekodieren', decode_tip: 'Letzte Rx-Periode auf der QSO-Frequenz dekodieren',
    auto_cq: 'Auto-CQ', auto_call: 'Auto-Ruf', auto_queue: 'Auto-Liste',
    dx_call: 'DX-Rufz.', dx_grid: 'DX-Loc.', reports: 'Rapporte', sent_rcvd: 'ges. %1, empf. %2',
    bearing: 'Az: %1   %2 km',
    lookup_tip: 'Rufzeichen in der Datenbank suchen.\nRechtsklick sucht das Rufzeichen auf QRZ.com.',
    add_tip: 'Rufzeichen und Locator zur Datenbank hinzufügen.\nRechtsklick sucht das Rufzeichen auf hamqth.com.',
    add_to_call3: 'Zu CALL3.TXT hinzufügen', call3_replace: '%1\nsteht schon in CALL3.TXT, ersetzen?',
    dx_call_tip: 'Rufzeichen der zu arbeitenden Station', dx_grid_tip: 'Locator der zu arbeitenden Station',
    report: 'Rapport', db: 'dB',
    report_tip: 'Signalrapport: Signal-Rausch-Verhältnis in 2500 Hz Referenzbandbreite (dB).',
    meter_power: 'PWR', meter_power_tip: 'Ausgangsleistung laut Funkgerät, bezogen auf seine volle Leistung.',
    meter_swr: 'SWR', meter_swr_tip: 'SWR laut Funkgerät: gelb über 1,5, rot über 2.',
    meter_alc: 'ALC',
    meter_alc_tip: 'ALC laut Funkgerät; bei FT8 sollte sie nicht ansprechen. Die Skala ist die des Geräts: meist 0 bis 1, beim TS-480 0 bis 5.',
    callers: 'Anrufer', next_caller: 'Nächster Anrufer', next_caller_tip: 'Der ersten wartenden Station in der Liste antworten',
    caller_tip: 'Doppelklick: dieser Station antworten',
    caller_calling: 'ruft', caller_working: 'im QSO', caller_postponed: 'zurückgestellt',
    caller_back: 'wieder da', caller_back_roger: 'wieder da, braucht RR73', caller_logged: 'geloggt', caller_gone: 'weg', caller_gone_tried: 'weg, keine Antwort',
    pounce: 'Lauern',
    cq_only: 'Nur CQ', cq_only_tip: 'Nur CQ-Nachrichten.',
    cq_73: 'CQ/73', cq_73_tip: 'Nur CQ- oder 73-Nachrichten.',
    pounce_tip: 'Ist dies gewählt und ein Rufzeichen im Feld DX-Rufz. eingetragen, wird die Station gerufen, sobald sie mit CQ oder 73 zu hören ist. Tx freigeben muss an sein: bis dahin geht nichts hinaus.',
    hold_tx: 'Tx-Freq halten', tx_first: 'Tx gerade/1.',
    hound_button_tip: 'FT8-Hound-Modus ein-/ausschalten.',
    rx_all_freqs: 'Rx alle Freq', rx_all_freqs_tip: 'Auch andere Hounds dekodieren, die über 1000 Hz NF rufen',
    hound: 'Hound', hound_tip: 'FT8-DXpeditionsmodus: Hound-Operator, der die DX-Station ruft.',
    hound_watchdog_label: 'HWD:%1m', special_activity: 'Besondere Betriebsaktivität',
    call_info: 'Rufinfo',
    heard_by_tab: 'Gehört von', heard_by_ask: 'PSK Reporter fragen',
    heard_by_ask_tip: 'Fragt alle fünf Minuten, solange Sie senden, und bis zehn Minuten danach pskreporter.info, wer Ihr Rufzeichen gehört hat. Nur Ihr Rufzeichen wird übertragen. Stationen, die Ihnen auf dem Band antworten, erscheinen auch ohne dies.',
    heard_by_setting: 'PSK Reporter fragen, wer mich hört (Reiter "Gehört von")', heard_by_asked: 'gefragt um %1 UTC',
    heard_by_none: 'Niemand in der letzten halben Stunde. Hier erscheinen Stationen, die Ihnen auf dem Band antworten, und mit gesetztem Haken die Meldungen von PSK Reporter über Sie.',
    heard_by_summary: 'Stationen: %1, Länder: %2 in den letzten 30 Minuten', heard_by_farthest: '; am weitesten %1, %2 km',
    heard_balance: 'Man hört Sie mit %1 dB gegenüber dem, wie Sie die anderen hören (Median; Stationen: %2)',
    heard_weak: 'Man hört Sie %1 dB schlechter als Sie die anderen (Median; Stationen: %2). Ist Ihre Leistung ähnlich, prüfen Sie NF-Pegel und ALC, Antenne und SWR.',
    heard_by_columns: 'UTC|Rufzeichen|Land|Locator|km|dB|Band|Tx Hz|Über', heard_by_air: 'auf dem Band',
    ignore_tab: 'Ignorieren', ignored_stations: 'Ignorierte Stationen',
    ignored_tip: 'Ein Rufzeichen auf dieser Liste, von Auto-Ignorieren oder von Hand eingetragen, erscheint nicht in der Bandaktivität, außer es ruft Sie, und die Automatik antwortet ihm nicht und ruft es nicht. Ein Rufzeichen je Zeile.',
    auto_ignore: 'Auto-Ignorieren',
    auto_ignore_tip: 'Läuft der Tx-Watchdog ab, während Auto-Ruf eine Station ruft, kommt sie auf die Ignorierliste.',
    add_station: 'Station hinzufügen', add_station_tip: 'Aktuelles DX-Rufzeichen zur Liste der ignorierten Stationen hinzufügen.',
    add_to_perm_ignore: 'Dauerhaft ignorieren',
    add_to_perm_ignore_tip: 'Die aktuelle Ignorierliste zur dauerhaften in den Einstellungen hinzufügen (ergänzt nur, entfernt nie).',
    clear: 'Leeren', clear_ignore_tip: 'Liste der ignorierten Stationen leeren: sie enthält dann nur noch die dauerhafte.',
    ignore_station: 'Station ignorieren', ignore_station_tip: 'Station auf die vorläufige Ignorierliste setzen.',
    others_tab: 'Weitere', mode_switching: 'Moduswechsel', smart_mode_switching: 'Intelligenter Moduswechsel',
    mode_switching_smart_tip: 'Auto-Ruf für so viele Perioden ohne jemanden zum Rufen, dann Auto-CQ für so viele unbeantwortete CQs, und wieder von vorn.\n\nLinksklick schaltet den Moduswechsel ein/aus.\nRechtsklick schaltet den intelligenten Moduswechsel ein.\nDieser hebt Tx-Freq halten während des Auto-Rufs auf und sucht vor dem ersten Auto-CQ eine freie Frequenz.',
    mode_now: 'Jetzt wechseln', mode_now_tip: 'Sofort von Auto-CQ zu Auto-Ruf wechseln.',
    free_freq_auto: 'Auto', free_freq_tip: 'Stellt die Tx-Frequenz automatisch nach der Aktivität auf dem Band ein.',
    free_freq_after: 'Freie Freq nach autom. Band-/Moduswechsel suchen', free_freq_wide: 'Breit (200-3000)', free_freq_narrow: 'Schmal (500-2000)',
    free_freq_follow: 'Tx auf ruhiger Frequenz halten', free_freq_follow_tip: 'Ist Tx freigegeben und kein QSO im Gang, wechselt die Tx-Frequenz an die ruhigste Stelle Ihrer halben Minute im Wasserfall, sobald die eigene 10 dB lauter ist. Nicht mit "Tx-Freq halten". Auch "Auto" sieht sich den Wasserfall dieser halben Minute an.',
    free_freq_hint: 'Ein Klick wählt einmal, jetzt, und die Statuszeile sagt was und warum. Ein Rechtsklick schaltet "Tx auf ruhiger Frequenz halten" ein oder aus: der Knopf ist grün, solange es an ist, und bei freigegebenem Tx ohne QSO wechselt die Tx-Frequenz dann selbst, wenn ihre Stelle 10 dB lauter wird als die ruhigste.',
    free_moved_waterfall: '%1: Tx von %2 auf %3 Hz, die ruhigste Stelle im Wasserfall Ihrer halben Minute',
    free_stays_waterfall: '%1: Tx bleibt auf %2 Hz, nirgends im Wasserfall Ihrer halben Minute ist es deutlich ruhiger',
    free_moved_decodes: '%1: Tx von %2 auf %3 Hz, abseits der Dekodierungen (Ihre halbe Minute noch nicht gehört)',
    free_stays_decodes: '%1: Tx bleibt auf %2 Hz, keine Dekodierungen in der Nähe (Ihre halbe Minute noch nicht gehört)',
    free_none: '%1: keine freie Tx-Frequenz zwischen %2 und %3 Hz',
    filtering: 'Filter',
    filtering_tip: 'Lässt in Bandaktivität und Auto-Ruf die Stationen weg, die die Reiter Filter und Präfixe und das Mindestsignal im Reiter Weitere ausfiltern. Eine Station, die uns ruft, und die im QSO werden immer gezeigt.',
    alerts_tab: 'Alarme', enable_alerts: 'Tonalarme einschalten',
    enable_alerts_tip: 'Tonalarme ein-/ausschalten. Sie erklingen auf dem Standard-Audiogerät, aber nicht, solange der Ausgang zum Funkgerät dieses Gerät ist.',
    audio_alerts: 'Tonalarme',
    alert_continent: 'Neuer Kontinent', alert_continent_band: 'Neuer Kontinent auf dem Band', alert_dxcc: 'Neues DXCC', alert_dxcc_band: 'Neues DXCC auf dem Band',
    alert_cq_zone: 'Neue CQ-Zone', alert_cq_zone_band: 'Neue CQ-Zone auf dem Band', alert_itu_zone: 'Neue ITU-Zone', alert_itu_zone_band: 'Neue ITU-Zone auf dem Band',
    alert_grid: 'Neuer Locator', alert_grid_band: 'Neuer Locator auf dem Band', alert_my_call: 'Mein Rufzeichen',
    alert_wanted: 'Gesuchte Rufzeichen, Locatoren, Präfixe und gerichtete Rufe', alert_dx_call: 'DX-Rufzeichen oder DX-Locator in der Nachricht', alert_cq: 'CQ in der Nachricht',
    alert_wanted_tip: 'Gesuchte Rufzeichen, Locatoren, Präfixe und gerichtete Rufe. Diese Art verwendet die Einträge von "Orange hervorheben" und "Blau hervorheben".',
    test_alerts: 'Test', test_alerts_tip: 'Alarmtöne testen.',
    alert_note_1: 'Tonalarme erklingen auf dem Standard-Audiogerät (meist die Lautsprecher des PCs).',
    alert_note_2: 'Das Funkgerät darf NICHT am Standardgerät hängen: ft-station spielt sie nicht auf dem Ausgabegerät des Funkgeräts ab.',
    alert_note_3: 'Stellen Sie den Reiter Farben sinnvoll ein, damit Sie sehen, welche Nachricht den Alarm ausgelöst hat.',
    alert_note_4: '"Gesuchte Rufzeichen, Locatoren, Präfixe und gerichtete Rufe" verwendet die Einträge von "Orange hervorheben" und "Blau hervorheben".',
    alert_note_page: 'Auch diese Seite spielt sie ab, solange sie auf einem anderen Rechner als dem des Programms geöffnet ist.',
    new_alerts_tip: 'Passt eine CQ rufende Station zur Auswahl, erklingt ein Ton und ihre Daten kommen ins Alarmprotokoll.',
    custom_alerts: 'Eigene Alarme',
    custom_alerts_tip: 'Hier lassen sich eigene Kriterien für Alarme festlegen.\nDurch Kommas getrennte Texte werden mit den CQ rufenden Stationen verglichen.\nMöglich sind Präfixe, Suffixe oder ganze Rufzeichen.\nBeispiel: SP,SQ,HF,SQ9FVE,FVE',
    alerts_log: 'Alarmprotokoll', alerts_log_tip: 'Hier steht der gesamte Verlauf der Alarme.',
    prefixes_tab: 'Präfixe', new_on_band: 'Neu auf Band', new_any: 'Neu',
    new_on_band_tip: 'In der Bandaktivität erscheinen nur Stationen mit auf dem Band neuem Rufzeichen/DXCC/Kontinent...',
    new_any_tip: 'In der Bandaktivität erscheinen nur Stationen mit neuem Rufzeichen/DXCC/Kontinent...',
    news_call: 'Rufzeichen', news_dxcc: 'DXCC', news_continent: 'Kontinent', news_grid: 'Locator', news_cq_zone: 'CQ-Zone', news_itu_zone: 'ITU-Zone',
    min_signal: 'Mindestsignal', min_signal_tip: 'Nur Stationen zeigen, deren Signal stärker ist als... Bei -30 aus.',
    prefix_filter: 'Präfixfilter:',
    prefix_filter_tip: 'Steuert den Präfixfilter\n- Aus: kein Präfixfilter\n- Ausschließen: gelistete Präfixe ausschließen\n- Einschließen: nur gelistete Präfixe',
    mode_off: 'Aus', mode_include: 'Einschließen', mode_exclude: 'Ausschließen', mode_show_only: 'Nur zeigen', mode_prefer: 'Bevorzugen',
    prefix_lines: 'Präfixe je Band:',
    prefix_lines_tip: "Liste der Präfixe und DXCC, die in der Bandaktivität ein- oder ausgeschlossen werden.\nMöglich sind Präfixe oder englische DXCC-Namen (mit '+' davor).\nJede Zeile enthält die Einträge für ein Band.\nBeispiel:\n80m:SP,GB,DE\n40m:+poland,+england,+germany",
    cq_dx_from: 'CQ DX ignorieren aus:', cq_dx_from_tip: 'Ignoriert Stationen Ihres eigenen Kontinents, die CQ DX rufen.',
    cq_targets: 'CQ-Ziele',
    cq_targets_tip: 'Hier lassen sich bestimmte CQ-Ziele ein- oder ausschließen, z. B. CQ EU, CQ SP usw.\nBei "Nur zeigen" erscheinen nur Stationen mit passendem CQ-Ziel.\nBei "Bevorzugen" haben passende CQ-Ziele Vorrang vor anderen Dekodierungen.',
    cq_target_list_tip: 'Durch Kommas getrennte Liste von CQ-Zielen.\nBeispiel: NA,AS,JA,TEST,VK',
    filter_callers: 'Filter auch auf Stationen anwenden, die uns rufen',
    filter_callers_tip: 'Prüft beim CQ-Rufen, ob die antwortende Station unseren Filter passiert.\nWenn nicht, antwortet ihr das Programm nicht automatisch.',
    auto_call_turn: 'Auto-Ruf #', auto_cq_turn: 'Auto-CQ #',
    alternate: 'Auto-CQ abwechselnd gerade/ungerade',
    alternate_tip: 'Bei eingeschaltetem Moduswechsel Tx gerade/ungerade zu Beginn jedes Auto-CQ-Zyklus abwechseln.',
    treat_73: '73 wie CQ behandeln',
    treat_73_tip: 'Bei "Nur CQ" auch Stationen zeigen, die 73/RR73 senden. Auto-Ruf ruft sie wie bei einem CQ.',
    priority: 'Vorrang:',
    priority_tip: 'Wen Auto-Ruf zuerst ruft. Neues Land zuerst: ein neues Land, dann ein neues Feld, dann die weiter entfernte, dann die stärkere. Zuletzt dekodiert: die zuletzt dekodierte Station. Signalstärke: die stärkste. Entfernung: die am weitesten entfernte.',
    new_country_first: 'Neues Land zuerst', last_decoded: 'Zuletzt dekodiert',
    strongest: 'Signalstärke', farthest: 'Entfernung',
    mode_switch_label: 'MS %1/%2',
    ignore_list: 'Ignorierliste', permanent_ignore: 'Dauerhafte Ignorierliste:',
    permanent_ignore_tip: 'Diese Rufzeichen kommen beim Start, bei „Leeren“ und sofort beim Eintragen hier auf die Ignorierliste.',
    reset_interval: 'Liste zurücksetzen alle, Minuten:',
    generate: 'Std.-Nachrichten erzeugen', generate_tip: 'Standardnachrichten für ein minimales QSO erzeugen',
    next: 'Nächste', next_tip: 'Nächste Tx-Nachricht vormerken', next_tx: 'Nächste %1',
    send_next_tip: 'Diese Nachricht im nächsten Tx-Intervall senden',
    now: 'Jetzt', now_tip: 'JETZT auf diese Tx-Nachricht umschalten',
    free_text_tip: 'Freitext eingeben (höchstens 13 Zeichen)\noder ein Makro aus der Liste wählen.\nENTER fügt den aktuellen Text zur Makroliste\nhinzu. Bearbeiten lässt sie sich in den Einstellungen (F2).',
    tx1_double_tip: 'Doppelklick schaltet um, ob ein QSO mit der Tx1-Nachricht beginnt',
    tx4_double_tip: 'Doppelklick wechselt in Tx4 zwischen RRR und RR73\nRR73 nur verwenden, wenn voraussichtlich keine Wiederholungen nötig sind',
    tx5_double_tip: 'Doppelklick stellt die Standardnachricht 73 wieder her',
    tx5_right_tip: 'Rechtsklick behält den Freitext von Tx5',
    tx_macros: 'Tx-Makros', tx_macros_tip: 'Vorgefertigte Freitexte einrichten', new_macro: 'Neues Makro',
    tx5_macros: 'Tx5-Makros',
    add: 'Hinzufügen', delete: 'Löschen',
    country_filter: 'Länderfilter:', decodes_hidden: 'Ausgeblendet:',
    qsos_sent: 'QSOs gesendet:', reset_counters: 'Zähler zurücksetzen', lookup: 'Suchen', qrz_lookup: 'Auf QRZ.com suchen',
    open_hint: 'Ein Ordner mit „Alles speichern“-Dateien von WSJT-X oder eine .wav-Datei auf dem Rechner, auf dem das Programm läuft.',
    realtime: 'Im Tempo des Empfangs, samt Wasserfall',
    cancel: 'Abbrechen', play: 'Abspielen', ok: 'OK',
    log_confirm: 'Mit OK das folgende QSO bestätigen:',
    log_call: 'Rufzeichen', log_start: 'Start', log_end: 'Ende',
    log_time_tip: 'UTC: Tag/Monat/Jahr Stunden:Minuten:Sekunden',
    log_freq_tip: 'Die Sendefrequenz, MHz',
    rpt_sent: 'Rpt gesendet', rpt_rcvd: 'Rpt empfangen', log_grid: 'Locator', log_name: 'Name',
    tx_power: 'Sendeleistung', retain: 'Behalten', comments: 'Kommentar', log_pick: 'QSOs',
    log_no_call: 'Achtung: das Feld DX-Rufz. ist leer.',
    log_bad_time: '%1: Tag/Monat/Jahr Stunden:Minuten:Sekunden, UTC.',
    log_bad_freq: 'Band: die Sendefrequenz in MHz.',
    log_bad_grid: 'Locator: vier oder sechs Zeichen, oder keiner.',
    log_logged: '%1 steht schon im Log: OK schreibt das QSO noch einmal.',
    log_logged_waiting: '%1 steht schon im Log und geht an die Website, sobald deren Seite verbunden ist: OK schreibt das QSO noch einmal.',
    log_complete: 'Der Austausch ist vollständig: beide Rapporte sind durch.',
    log_no_report: 'Der Austausch ist nicht vollständig: der Rapport der Gegenstation fehlt.',
    log_not_sent: 'Der Austausch ist nicht vollständig: unser Rapport wurde nicht gesendet.',
    log_not_acked: 'Der Austausch ist nicht vollständig: die Gegenstation hat unseren Rapport nicht bestätigt.',
    log_not_rogered: 'Der Austausch ist nicht vollständig: wir haben den Rapport der Gegenstation nicht bestätigt.',
    general: 'Allgemein', station_details: 'Stationsdaten', my_call: 'Mein Rufz.:', my_grid: 'Mein Locator:',
    display: 'Anzeige', blank_line: 'Leerzeile zwischen Dekodierperioden',
    blank_line_tip: 'Trennzeile zwischen den Perioden in der Bandaktivität einfügen.',
    blank_line_time: 'Leerzeile mit Zeitstempel',
    blank_line_time_tip: 'Trennzeile zwischen den Perioden mit der Zeit der Periode zeigen.',
    principal_prefix: 'Hauptpräfix statt Ländername zeigen',
    behavior: 'Verhalten', rr73: 'RR73 statt RRR',
    tx_qsy_allowed: 'Änderung der Tx-Frequenz beim Senden erlauben',
    tx_qsy_allowed_tip: 'Manche Funkgeräte können beim Senden keine CAT-Befehle verarbeiten. Im Split-Betrieb muss diese Option dann eventuell ausgeschaltet werden.',
    quick_call: 'Doppelklick auf Rufzeichen gibt Tx frei', quick_call_tip: 'Automatischer Sendebetrieb.',
    clock_group: 'Uhr',
    clock_sync: 'Zeit von Zeitservern nehmen (SNTP)',
    clock_sync_tip: 'FT8 und FT4 brauchen eine Uhr, die höchstens eine Sekunde von UTC abweicht. Das Programm fragt die Server alle 15 Minuten und führt danach eine eigene Zeit: für Perioden, Senden und Log. Die Uhr des Rechners bleibt unverändert, also sind keine Administratorrechte nötig.',
    time_servers: 'Zeitserver:',
    time_servers_tip: 'Namen von NTP-Servern, mit :Port, wenn er nicht 123 ist; mehrere durch Leerzeichen getrennt. Genommen wird der schnellste.',
    clock_label: 'Uhr %1 s', clock_tip: 'UTC laut %1: %2 s gegenüber der Uhr des Rechners',
    clock_asking: 'Uhr: Abfrage', clock_no_server: 'Uhr: kein Server',
    tx_watchdog: 'Tx-Watchdog, Minuten:', watchdog_off: '0 ist aus',
    watchdog_label: 'WD:%1m', runaway: 'Tx-Watchdog abgelaufen',
    tune_watchdog: 'Abstimm-Watchdog, Sekunden:',
    audio: 'Audio', soundcard: 'Soundkarte', input: 'Eingang:', output: 'Ausgang:', channel: 'Kanal:',
    mono: 'Mono', left: 'Links', right: 'Rechts', tx_level: 'Tx-Pegel, dB:',
    system_default: 'Systemstandard',
    save_directory: 'Speicherordner', location: 'Ort:',
    radio: 'Funkgerät', rig: 'Gerät:', rig_none: 'Keine', cat_control: 'CAT-Steuerung',
    host: 'Host:', port: 'Port:', rig_mode_none: 'Unverändert',
    split_operation: 'Split-Betrieb', split_none: 'Keine', split_none_tip: 'Kein Split (nicht empfohlen).',
    split_rig: 'Gerät', split_rig_tip: 'VFO A+B für Split verwenden (geht mit vielen Geräten, belegt aber beide VFOs).',
    split_fake_it: 'Simuliert',
    split_fake_it_tip: 'Nur VFO A für Split verwenden (das Programm ändert beim Senden vorübergehend die Frequenz des Geräts).',
    rig_data: 'Gerätedaten', pwr_and_swr: 'PWR und SWR lesen und anzeigen',
    pwr_and_swr_tip: 'Liest beim Senden PWR und SWR des Geräts und zeigt sie an. Auch ALC, wenn das Gerät sie liefert; was es nicht liefert, wird nicht gezeigt.',
    halt_swr: 'Tx stoppen bei SWR > 2,5', halt_swr_tip: 'Sofort aufhören zu senden, wenn das SWR 2,5 übersteigt.',
    poll_interval: 'Abfrageintervall:', poll_suffix: 's',
    poll_interval_tip: 'Abstand der Statusabfragen. Bei längeren Abständen werden Änderungen am Gerät später erkannt.',
    serial_port: 'Serieller Port:', serial_port_tip: 'Serieller Port für die CAT-Steuerung.',
    network_server: 'Netzwerkserver:',
    network_server_tip: 'Optional: Hostname und Port des Netzwerkdienstes.\nLeer lassen für einen sinnvollen Standard auf diesem Rechner.\nFormate:\n\tHostname:Port\n\tIPv4-Adresse:Port\n\t[IPv6-Adresse]:Port',
    usb_device: 'USB-Gerät:',
    usb_device_tip: 'Optional: Kennung des Geräts.\nLeer lassen für einen sinnvollen Standard des Funkgeräts.\nFormat:\n\t[VID[:PID[:VENDOR[:PRODUCT]]]]',
    serial_port_parameters: 'Parameter des seriellen Ports', baud_rate: 'Baudrate:',
    baud_rate_tip: 'Datenrate des seriellen Ports; muss zur Einstellung des Funkgeräts passen.',
    data_bits: 'Datenbits', data_bits_tip: 'Anzahl der Datenbits der CAT-Schnittstelle des Funkgeräts (meist acht).',
    default_value: 'Standard', seven: 'Sieben', eight: 'Acht',
    stop_bits: 'Stoppbits', stop_bits_tip: 'Anzahl der Stoppbits der CAT-Schnittstelle des Funkgeräts (siehe dessen Handbuch).',
    one: 'Eins', two: 'Zwei',
    handshake: 'Handshake', handshake_tip: 'Flusssteuerung zwischen diesem Rechner und der CAT-Schnittstelle des Funkgeräts (meist "Keine", manche brauchen "Hardware").',
    handshake_none: 'Keine', hardware: 'Hardware',
    force_control_lines: 'Steuerleitungen festlegen', force_control_lines_tip: 'Besondere Steuerung der Steuerleitungen des CAT-Ports.',
    high: 'High', low: 'Low',
    test_cat: 'CAT testen',
    test_cat_tip: 'Versucht, das Funkgerät mit diesen Einstellungen zu verbinden. Der Knopf wird grün, wenn es klappt, und rot bei einem Problem.',
    test_ptt: 'PTT testen',
    test_ptt_tip: 'Versucht, den Sender einzuschalten.\nNochmals klicken schaltet ihn aus. Normalerweise sollte\nkeine Leistung abgegeben werden, da kein Ton erzeugt wird.\nPrüfen Sie, ob die Tx-Anzeigen an Funkgerät und\nInterface wie erwartet reagieren.',
    ptt_method: 'PTT-Methode',
    vox_tip: 'Keine PTT-Schaltung: die VOX des Funkgeräts tastet den Sender. Für Stationen ohne Funkgeräte-Interface.',
    dtr_tip: 'Schaltet die PTT über die RS-232-Steuerleitung DTR; dafür ist eine passende Schaltung nötig. Auch manche käuflichen Interfaces arbeiten so. Möglich ist die DTR-Leitung des CAT-Ports oder eines anderen seriellen Ports.',
    cat_tip: 'Manche Funkgeräte schalten die PTT per CAT-Befehl;\nwählen Sie dies, wenn Ihres das kann und Sie\nkein anderes PTT-Interface haben.',
    rts_tip: 'Schaltet die PTT über die RS-232-Steuerleitung RTS; dafür ist eine passende Schaltung nötig. Auch manche käuflichen Interfaces arbeiten so. Möglich ist die RTS-Leitung des CAT-Ports oder eines anderen seriellen Ports. Am CAT-Port nicht verfügbar, wenn dort Hardware-Flusssteuerung verwendet wird.',
    ptt_port_tip: 'Der serielle RS-232-Port für die PTT; verfügbar, wenn oben DTR oder RTS gewählt ist. Es kann derselbe sein wie für die CAT-Steuerung.',
    the_cat_port: 'der CAT-Port',
    audio_source: 'Audioquelle beim Senden',
    audio_source_tip: 'Manche Funkgeräte wählen den Audioeingang per CAT-Befehl;\nhier wird eingestellt, welcher Eingang verwendet wird\n(falls vorhanden, ist Rear/Data meist am besten).',
    hamlib_library: 'Hamlib-Bibliothek:',
    hamlib_library_tip: 'Wo die Hamlib-Bibliothek liegt. Leer: die von Hamlib aktualisieren installierte, sonst die des Systems; die von WSJT-X geht auch (libhamlib-4.dll in dessen Ordner bin unter Windows).',
    hamlib_missing: 'Keine Hamlib-Bibliothek (%1): nur Hamlib NET rigctl und VOX.',
    hamlib_missing_omnirig: 'Keine Hamlib-Bibliothek (%1): nur Hamlib NET rigctl, OmniRig und VOX.',
    in_use: 'In Gebrauch:',
    update_hamlib: 'Hamlib aktualisieren',
    update_hamlib_tip: 'Lädt Hamlib %1, die mit diesem Programm erprobte Version, aus den Veröffentlichungen von Hamlib und prüft sie per SHA256. Sie wird ab dem nächsten Programmstart verwendet, solange Hamlib-Bibliothek leer ist; die jetzige Bibliothek bleibt, wo sie ist.',
    revert_update: 'Zurücknehmen',
    revert_update_tip: 'Ab dem nächsten Programmstart wieder die Bibliothek verwenden, die das Update ersetzt hat.',
    backed_up: 'Gesichert:',
    backed_up_none: 'keine',
    downloading: 'Wird geladen…',
    after_restart: 'Wird ab dem nächsten Programmstart verwendet.',
    colors: 'Farben', decode_highlighting: 'Hervorhebung der Dekodierungen',
    kind_cq: 'CQ in der Nachricht', kind_my_call: 'Mein Rufzeichen in der Nachricht', kind_tx: 'Gesendete Nachricht',
    kind_dxcc: 'Neues DXCC', kind_dxcc_band: 'Neues DXCC auf dem Band',
    kind_grid: 'Neuer Locator', kind_grid_band: 'Neuer Locator auf dem Band',
    kind_call: 'Neues Rufzeichen', kind_call_band: 'Neues Rufzeichen auf dem Band',
    kind_continent: 'Neuer Kontinent', kind_continent_band: 'Neuer Kontinent auf dem Band',
    kind_cq_zone: 'Neue CQ-Zone', kind_cq_zone_band: 'Neue CQ-Zone auf dem Band',
    kind_itu_zone: 'Neue ITU-Zone', kind_itu_zone_band: 'Neue ITU-Zone auf dem Band',
    fg_unset: 'keine Schriftfarbe', bg_unset: 'keine Hintergrundfarbe',
    highlighting_tip: 'Mit den Kästchen ein- oder ausschalten; ein Rechtsklick ändert oder entfernt Schrift- und Hintergrundfarbe oder stellt den Eintrag zurück. Durch Ziehen ändert sich der Vorrang: weiter oben geht vor.\n\nSchrift- und Hintergrundfarbe können jeweils gesetzt sein oder nicht; nicht gesetzt heißt, dass diese Art keine Farbe vergibt und Einträge mit niedrigerem Vorrang gelten können.',
    foreground_color: 'Schriftfarbe ...', unset_foreground: 'Schriftfarbe entfernen',
    background_color: 'Hintergrundfarbe ...', unset_background: 'Hintergrundfarbe entfernen',
    reset_item: 'Diesen Eintrag auf Standard zurücksetzen',
    reset_1: 'Hervorhebung auf Standard 1 zurücksetzen', reset_2: 'Hervorhebung auf Standard 2 zurücksetzen',
    reset_tip: 'Setzt alle Einträge oben auf Standardwerte und Standardvorrang zurück.',
    rescan_log: 'ADIF-Log neu einlesen', rescan_log_tip: 'Liest das ADIF-Log neu ein, um schon Gearbeitetes zu erkennen',
    by_mode: 'Nach Modus hervorheben', by_mode_tip: 'Neue DXCC-Gebiete, Locatoren und Rufzeichen je Modus anzeigen.',
    only_fields: 'Nur Locator-Großfelder gesucht', only_fields_tip: 'Locatoren nur hervorheben, wenn das Großfeld noch nicht gearbeitet ist',
    wae: 'Zusätzliche WAE-Gebiete einbeziehen', also_73: 'Auch Nachrichten mit 73 oder RR73 hervorheben',
    highlight_orange: 'Orange hervorheben:', highlight_blue: 'Blau hervorheben:',
    highlight_orange_tip: 'Hebt Rufzeichen oder Locatoren orange hervor. Sie werden durch Kommas getrennt, und nach jedem Rufzeichen muss ein Komma stehen.\nEin Präfix aus zwei oder drei Zeichen endet mit Semikolon (SP;), und ein CQ-Ziel steht zwischen Kommas (,EU,).',
    highlight_blue_tip: 'Hebt Rufzeichen oder Locatoren blau hervor. Sie werden durch Kommas getrennt, und nach jedem Rufzeichen muss ein Komma stehen.\nEin Präfix aus zwei oder drei Zeichen endet mit Semikolon (SP;), und ein CQ-Ziel steht zwischen Kommas (,EU,).',
    advanced: 'Erweitert', decoding: 'Dekodierung', depth: 'Schnelle Phase:', preset: 'Hintergrund:',
    fast: 'Schnell', normal: 'Normal', deep: 'Tief',
    economy: 'Sparsam', recommended: 'Empfohlen', maximum: 'Maximum',
    band_from: 'Von, Hz:', band_to: 'Bis, Hz:',
    reporting: 'Meldungen', network_services: 'Netzwerkdienste',
    psk: 'Meldungen an PSK Reporter einschalten', antenna: 'Antenne:',
    udp_group: 'UDP-Server', udp_server: 'UDP-Server:', udp_port: 'Portnummer des UDP-Servers:',
    accept_udp: 'UDP-Anfragen annehmen',
    secondary_udp: 'Zweiter UDP-Server', adif_broadcast_enabled: 'Geloggte Verbindungen als ADIF aussenden',
    server_name: 'Servername oder IP-Adresse:', server_port: 'Portnummer des Servers:',
    web_group: 'Weboberfläche', web_lan: 'Diese Seite für das lokale Netz öffnen',
    web_lan_hint: 'Die Statuszeile zeigt dann die Adresse für andere Geräte. Wer die Seite öffnet, steuert die Station, auch das Senden.',
    web_lan_tip: 'Aus: die Seite gibt es nur auf diesem Rechner. An: auch für die Rechner des lokalen Netzes, unter der Adresse dieses Rechners und demselben Port. Mit --listen gestartet, verwendet das Programm die dort genannte Adresse, und dies ändert nichts. Die Fensterversion stellt die Seite nur bereit, solange dies an ist.',
    web_names: 'Namen im Netz:',
    web_names_tip: 'Namen, unter denen die Seite außer der Adresse dieses Rechners erreichbar ist, etwa der von einem Proxy im Netz (ft.lan); mehrere durch Leerzeichen getrennt. Unter einem hier fehlenden Namen öffnet sich die Seite nicht, damit eine Website aus dem Internet die Station nicht unter eigenem Namen erreicht.',
    filter_tab: 'Länderfilter', country_filter_group: 'Länderfilter',
    filter_exclude: 'Ausschließen: ausgeschlossene Länder ausblenden und nie arbeiten',
    filter_hunt: 'Gesucht: nur die gesuchten Länder zeigen',
    filter_continents: 'Nur die Kontinente:',
    continents: ['Afrika', 'Antarktis', 'Asien', 'Europa', 'N-Amerika', 'Ozeanien', 'S-Amerika'],
    filter_explained: 'Entscheidet nach DXCC-Gebiet, nicht nach Textvergleich. Ein Land steht höchstens auf einer Liste. Ein ausgeschlossenes Land erscheint weder in Bandaktivität noch in Rx-Frequenz, wird nicht per UDP an andere Programme gegeben und nicht gearbeitet: die Ablaufautomatik antwortet ihm nie, was es auch sendet, es kommt nicht in DX-Rufz., und keine Nachricht geht an es hinaus. Seine Stationen sind nach ihrem Heimatrufzeichen ausgeschlossen, wo immer sie arbeiten: sind die USA ausgeschlossen, dann auch DL/K1ABC in Deutschland und K1ABC/MM auf See. Gesucht zeigt nur die gesuchten Länder und geht vor: schaltet man es aus, blenden die Ausschlüsse aus, was sie vorher ausblendeten. Gesucht und die Kontinente blenden nur aus und richten sich nach dem Standort: die Automatik beginnt nichts mit einer so ausgeblendeten Station, ein laufendes QSO geht weiter, und von Hand kann man sie weiterhin rufen. Sie blenden auch Dekodierungen aus, deren Land sich nicht bestimmen lässt: Freitext oder ein unaufgelöstes Rufzeichen <...>.',
    find_country: 'Tippen, um ein Land zu finden…',
    show_all: 'Alle', show_excluded: 'Ausgeschlossen: %1', show_wanted: 'Gesucht: %1',
    untick_shown: 'Gezeigte abwählen',
    col_exclude: 'Ausschließen', col_hunt: 'Gesucht', col_country: 'Land',
    exclude_country: 'Ausschließen: %1', hunt_country: 'Gesucht: %1',
    not_in_cty: '%1 — nicht in cty.dat',
    no_cty: 'Es gibt keine cty.dat, also keine Länder zum Ankreuzen, und der Filter kann sie nicht unterscheiden.',
    hunt_empty: 'Gesucht bewirkt nichts, solange kein Land angekreuzt ist.',
    quick_exclude: 'Ausschließen (%1)',
    quick_exclude_tip: 'Ausgeschlossene Länder ausblenden und nie arbeiten. Die Listen stehen in Einstellungen, Länderfilter.',
    quick_hunt: 'Gesucht (%1)',
    quick_hunt_tip: 'Nur die gesuchten Länder zeigen. Ausgeschaltet bleiben die Ausschlüsse, wie sie sind.',
    quick_continents: 'Kontinente:',
    quick_continents_tip: 'Nur die gedrückten Kontinente zeigen; ist keiner gedrückt, alle.',
    site_tab: 'Diplom-Website', callbook_tab: 'Callbook', automation_tab: 'Automatik', site_enabled: 'Geloggte QSOs an uahamaward.com senden',
    websocket_port: 'WebSocket-Port:',
    language_tab: 'Sprache', language: 'Sprache der Oberfläche:',
    off: 'aus',
    qrz_user: 'QRZ.com-Benutzer:', password: 'Passwort:',
    config_dir: 'Einstellungen, Log und cty.dat liegen in %1',
    receiving: 'Empfang', playback: 'Aufnahmen werden abgespielt', monitor_off: 'Kein Empfang',
    tx_status: 'Tx: %1', last_tx: 'Letzte Tx: %1', simulated: '(eine Aufnahme: nichts geht hinaus)',
    rig_none_status: 'Gerät: keines', rig_connected: 'Gerät: %1 MHz', rig_off: 'Gerät: keine Verbindung',
    clipping: 'Übersteuerung %1 %',
    filter_status: 'Filter: %1 (%2 ausgeblendet)',
    status_hunting: 'gesucht %1', status_excluding: 'ausgeschlossen %1',
    site_connected: 'UaHam: verbunden, %1 gesendet', site_waiting: 'UaHam: wartet auf %1', site_unsent: ', %1 noch nicht gesendet',
    connected_on_port: 'verbunden auf Port %1', waiting_on_port: 'wartet auf einen Browser an Port %1',
    site_error: 'Fehler: %1',
    add_qrz: 'Unter Einstellungen → Callbook ein QRZ.com-Konto eintragen, um zu sehen, wer das ist.',
    open_qrz: 'Auf qrz.com öffnen', qrz_failed: 'QRZ.com: %1',
    logged: 'QSO mit %1 geloggt', logged_simulated: 'QSO mit %1 vollständig (eine Aufnahme: nicht geloggt)',
    playback_done: 'Aufnahmen abgespielt',
    new_entity: 'neues Land', new_square: 'neues Feld', worked_before: 'schon gearbeitet',
    cq_elsewhere: 'ein CQ für andere', background_wave: 'nach Ablauf der Antwortfrist gefunden',
    low_confidence: 'gefunden, indem ein Teil als bekannt galt, und passt schlecht zum Signal',
    doubt_square: 'das Feld liegt nicht im Land des Rufzeichens: höchstwahrscheinlich hat das niemand gesendet',
    doubt_no_country: 'kein Land hat dieses Rufzeichen: höchstwahrscheinlich hat das niemand gesendet',
    doubt_hash_square: 'ein Feld von einem nur als Hash gehörten Rufzeichen: höchstwahrscheinlich hat das niemand gesendet',
    doubt_rover: 'ein Rover, /R, arbeitet in UKW-Contesten, nicht auf diesem Band: höchstwahrscheinlich hat das niemand gesendet',
    doubt_free_text: 'Freitext aus dreizehn Zeichen ohne Leerzeichen: höchstwahrscheinlich hat das niemand gesendet',
    doubt_telemetry: 'Telemetrie, die fast nie gesendet wird: höchstwahrscheinlich hat das niemand gesendet',
    doubt_contest: 'ein Contest-Austausch von einem sonst nicht gehörten Rufzeichen: außerhalb eines Contests hat das höchstwahrscheinlich niemand gesendet',
    doubt_hash_fox: 'eine DXpeditions-Nachricht von einem nur als Hash gehörten Fox: höchstwahrscheinlich hat das niemand gesendet',
    set_call: 'Mein Rufz. und Mein Locator in den Einstellungen eintragen.',
  },
  fr: {
    offline: 'Pas de connexion au programme. Nouvel essai…',
    mode: 'Mode', band: 'Bande', mhz: 'MHz', hz: 'Hz',
    open_recordings: 'Ouvrir des enregistrements…', settings: 'Réglages',
    select: 'Choisir', select_tip: 'Choisir parmi les dossiers de la machine où tourne le programme.',
    up: 'Monter', up_tip: 'Le dossier qui contient celui-ci', places: 'Emplacements', look_in: 'Regarder dans :',
    file: 'Fichier', view_menu: 'Affichage', decode_menu: 'Décoder', settings_menu: 'Réglages…',
    delete_saved: 'Supprimer tous les fichiers *.wav et *.c2 enregistrés', confirm_delete: 'Confirmer la suppression',
    delete_saved_ask: 'Voulez-vous vraiment supprimer tous les fichiers *.wav et *.c2 de "%1" ?',
    delete_saved_note: 'Seuls les enregistrements créés par "Enregistrer" sont supprimés : les autres fichiers restent.',
    yes: 'Oui', no: 'Non',
    enable_ap: 'Activer AP',
    wide_graph: 'Wide Graph', wide_graph_tip: 'Affiche la cascade',
    dark_style: 'Thème sombre',
    agcc: 'AGCc',
    agcc_tip: "Compensation de l'AGC : égalise le gain du récepteur au début de chaque période. Pour un récepteur dont l'AGC est active.",
    save_menu: 'Enregistrer', save_none: 'Aucun', save_decoded: 'Enregistrer les décodés', save_all: 'Tout enregistrer',
    remove_after_30_days: 'Supprimer les fichiers enregistrés après 30 jours',
    all_txt_one: 'Ne pas diviser ALL.TXT', all_txt_yearly: 'Diviser ALL.TXT par année',
    all_txt_monthly: 'Diviser ALL.TXT par mois', all_txt_off: 'Ne pas écrire ALL.TXT',
    help_menu: 'Aide', about: 'À propos de FT Station', author_role: 'Ingénieur logiciel',
    disclaimer: "FT Station est fourni sans aucune garantie. Vous l'utilisez à vos risques : l'auteur n'est responsable d'aucun dommage lié à son utilisation.",
    band_activity: 'Activité de la bande', rx_frequency: 'Fréquence Rx', number: '#', message: 'Message',
    controls: 'Commandes', start: 'Début', start_tip: 'Fréquence au bord gauche de la cascade',
    bins_per_pixel: 'Bins/pixel', bins_per_pixel_tip: "Facteur de compression de l'échelle des fréquences",
    n_avg: 'N moy.', n_avg_tip: 'Nombre de FFT moyennées (règle la vitesse de défilement de la cascade)',
    palette: 'Palette', palette_tip: 'Choisir la palette de la cascade',
    flatten: 'Aplanir', flatten_tip: 'Aplanit la ligne de base du spectre sur la bande décodée.',
    gain: 'Gain', gain_tip: 'Gain de la cascade', zero: 'Zéro', zero_tip: 'Zéro de la cascade',
    time_stamp: 'Heure', time_stamp_tip: "Position de l'heure au-dessus de chaque ligne d'intervalle",
    stamp_off: 'Arrêt', stamp_left: 'Gauche', stamp_right: 'Droite', wf_bars: 'Barres', wf_freq: 'Fréq',
    spec_current: 'Actuel', spec_cumulative: 'Cumulé', spec_linear_avg: 'Moy. linéaire', spec_tip: 'Choisir les données du spectre affiché',
    smooth: 'Lisser', smooth_tip: 'Lissage du spectre en moyenne linéaire',
    spec_percent: 'Spec', spec_percent_tip: 'Règle la part de la fenêtre occupée par le spectre.',
    spec_gain: 'Gain du spectre', spec_zero: 'Zéro du spectre',
    log_qso: 'Noter le QSO',
    log_qso_tip: "Écrit un QSO dans le log : la fenêtre montre ce qui y sera noté, et OK l'écrit.",
    monitor: 'Moniteur', erase: 'Effacer', enable_tx: 'Activer Tx', halt_tx: 'Arrêter Tx',
    stop: 'Stop', stop_tip: "Arrêter l'écoute ou la lecture des enregistrements.",
    tune: 'Accorder', tune_tip: 'Activer ou couper une porteuse Tx pure', seconds_left: '%1 s',
    pwr: 'Pwr', pwr_tip: "Gain numérique d'émission %1 dB",
    erase_tip: 'Efface la fenêtre de droite. Double-clic pour effacer les deux fenêtres.',
    decode: 'Décoder', decode_tip: 'Décoder la dernière période Rx à la fréquence du QSO',
    auto_cq: 'CQ auto', auto_call: 'Appel auto', auto_queue: 'File auto',
    dx_call: 'Indicatif DX', dx_grid: 'Locator DX', reports: 'Reports', sent_rcvd: 'env. %1, reçu %2',
    bearing: 'Az : %1   %2 km',
    lookup_tip: "Chercher l'indicatif dans la base.\nClic droit : chercher l'indicatif sur QRZ.com.",
    add_tip: "Ajouter l'indicatif et le locator à la base.\nClic droit : chercher l'indicatif sur hamqth.com.",
    add_to_call3: 'Ajouter à CALL3.TXT', call3_replace: '%1\nest déjà dans CALL3.TXT, voulez-vous le remplacer ?',
    dx_call_tip: 'Indicatif de la station à contacter', dx_grid_tip: 'Locator de la station à contacter',
    report: 'Report', db: 'dB',
    report_tip: 'Report : rapport signal/bruit dans une bande de référence de 2500 Hz (dB).',
    meter_power: 'PWR', meter_power_tip: 'Puissance de sortie lue sur le poste, par rapport à sa pleine puissance.',
    meter_swr: 'ROS', meter_swr_tip: 'ROS lu sur le poste : jaune au-dessus de 1,5, rouge au-dessus de 2.',
    meter_alc: 'ALC',
    meter_alc_tip: "ALC lue sur le poste ; en FT8, mieux vaut qu'elle n'agisse pas. L'échelle est celle du poste : 0 à 1 sur la plupart, 0 à 5 sur le TS-480.",
    callers: 'Appelants', next_caller: 'Appelant suivant', next_caller_tip: 'Répondre à la première station en attente dans la file',
    caller_tip: 'Double-clic : répondre à cette station',
    caller_calling: 'appelle', caller_working: 'en QSO', caller_postponed: 'reporté',
    caller_back: 'de retour', caller_back_roger: 'de retour, attend RR73', caller_logged: 'au log', caller_gone: 'parti', caller_gone_tried: 'parti, sans réponse',
    pounce: "À l'affût",
    cq_only: 'CQ seuls', cq_only_tip: 'Messages CQ seulement.',
    cq_73: 'CQ/73', cq_73_tip: 'Messages CQ ou 73 seulement.',
    pounce_tip: "Avec cette option et un indicatif dans le champ Indicatif DX, la station est appelée dès qu'on l'entend lancer CQ ou envoyer 73. Activer Tx doit être enclenché : rien ne part avant.",
    hold_tx: 'Bloquer fréq Tx', tx_first: 'Tx pair/1er',
    hound_button_tip: 'Activer ou désactiver le mode Hound FT8.',
    rx_all_freqs: 'Rx toutes fréq', rx_all_freqs_tip: 'Décoder aussi les autres Hounds qui appellent au-dessus de 1000 Hz audio',
    hound: 'Hound', hound_tip: 'Mode DXpédition FT8 : opérateur Hound appelant le DX.',
    hound_watchdog_label: 'HWD:%1m', special_activity: 'Activité spéciale',
    call_info: 'Infos appel',
    heard_by_tab: 'Entendu par', heard_by_ask: 'Interroger PSK Reporter',
    heard_by_ask_tip: "Toutes les cinq minutes pendant que vous émettez, et jusqu'à dix minutes après, demande à pskreporter.info qui a entendu votre indicatif. Seul votre indicatif est envoyé. Les stations qui vous répondent sur l'air apparaissent ici sans cela.",
    heard_by_setting: 'Demander à PSK Reporter qui m\'entend (onglet "Entendu par")', heard_by_asked: 'demandé à %1 UTC',
    heard_by_none: "Personne dans la dernière demi-heure. Les stations qui vous répondent sur l'air apparaissent ici et, si la case est cochée, les rapports de PSK Reporter à votre sujet.",
    heard_by_summary: 'Stations : %1, pays : %2 dans les 30 dernières minutes', heard_by_farthest: ' ; la plus lointaine %1, %2 km',
    heard_balance: "On vous entend à %1 dB par rapport à ce que vous entendez d'eux (médiane ; stations : %2)",
    heard_weak: "On vous entend %1 dB moins bien que vous ne les entendez (médiane ; stations : %2). Si votre puissance est proche de la leur, vérifiez le niveau audio et l'ALC, l'antenne et le ROS.",
    heard_by_columns: 'UTC|Indicatif|Pays|Locator|km|dB|Bande|Tx Hz|Via', heard_by_air: "sur l'air",
    ignore_tab: 'Ignorer', ignored_stations: 'Stations ignorées',
    ignored_tip: "Un indicatif de cette liste, placé par Ignorer auto ou à la main, n'apparaît pas dans Activité de la bande sauf s'il vous appelle, et l'automate ne lui répond pas et ne l'appelle pas. Un indicatif par ligne.",
    auto_ignore: 'Ignorer auto',
    auto_ignore_tip: "Si le chien de garde Tx expire pendant qu'Appel auto appelle une station, celle-ci est ajoutée à la liste des ignorés.",
    add_station: 'Ajouter la station', add_station_tip: "Ajouter l'Indicatif DX actuel à la liste des stations ignorées.",
    add_to_perm_ignore: 'Toujours ignorer',
    add_to_perm_ignore_tip: 'Ajouter la liste actuelle des ignorés à la liste permanente des réglages (ajoute seulement, ne retire jamais).',
    clear: 'Vider', clear_ignore_tip: "Vider la liste des stations ignorées : il n'y reste que la liste permanente.",
    ignore_station: 'Ignorer la station', ignore_station_tip: 'Ajouter la station à la liste temporaire des ignorés.',
    others_tab: 'Autres', mode_switching: 'Changement de mode', smart_mode_switching: 'Changement de mode intelligent',
    mode_switching_smart_tip: 'Appel auto pendant tant de périodes sans personne à appeler, puis CQ auto pour tant de CQ sans réponse, et ainsi de suite.\n\nClic gauche : active ou coupe le changement de mode.\nClic droit : active le changement de mode intelligent.\nLe mode intelligent coupe Bloquer fréq Tx pendant le cycle Appel auto et cherche une fréquence libre avant le premier CQ auto.',
    mode_now: 'Changer maintenant', mode_now_tip: 'Passer immédiatement de CQ auto à Appel auto.',
    free_freq_auto: 'Auto', free_freq_tip: "Règle automatiquement la fréquence Tx d'après l'activité de la bande.",
    free_freq_after: 'Chercher une fréq libre après changement auto de bande/mode', free_freq_wide: 'Large (200-3000)', free_freq_narrow: 'Étroit (500-2000)',
    free_freq_follow: 'Garder la Tx sur une fréquence calme', free_freq_follow_tip: 'Tx activée et sans QSO en cours, déplace la fréquence Tx vers l\'endroit le plus calme de votre demi-minute dans la cascade dès que la sienne est 10 dB plus forte. Pas avec "Bloquer fréq Tx". "Auto" regarde aussi la cascade de cette demi-minute.',
    free_freq_hint: 'Un clic choisit une fois, maintenant, et la barre d\'état dit quoi et pourquoi. Un clic droit active ou coupe "Garder la Tx sur une fréquence calme" : le bouton est vert tant que c\'est actif et, Tx activée sans QSO en cours, la fréquence Tx se déplace seule quand son emplacement devient 10 dB plus fort que le plus calme.',
    free_moved_waterfall: "%1 : Tx de %2 à %3 Hz, l'endroit le plus calme de la cascade dans votre demi-minute",
    free_stays_waterfall: '%1 : la Tx reste sur %2 Hz, aucun endroit nettement plus calme dans votre demi-minute de la cascade',
    free_moved_decodes: "%1 : Tx de %2 à %3 Hz, à l'écart des décodages (votre demi-minute pas encore écoutée)",
    free_stays_decodes: '%1 : la Tx reste sur %2 Hz, aucun décodage à proximité (votre demi-minute pas encore écoutée)',
    free_none: '%1 : aucune fréquence Tx libre entre %2 et %3 Hz',
    filtering: 'Filtrage',
    filtering_tip: "Écarte d'Activité de la bande et d'Appel auto les stations filtrées par les onglets Filtrage et Préfixes et par le Signal min de l'onglet Autres. Une station qui nous appelle et celle en QSO sont toujours affichées.",
    alerts_tab: 'Alertes', enable_alerts: 'Activer les alertes sonores',
    enable_alerts_tip: 'Active ou coupe les alertes sonores. Elles sont jouées sur le périphérique audio par défaut, sauf tant que la sortie vers le poste est ce périphérique.',
    audio_alerts: 'Alertes sonores',
    alert_continent: 'Nouveau continent', alert_continent_band: 'Nouveau continent sur la bande', alert_dxcc: 'Nouveau DXCC', alert_dxcc_band: 'Nouveau DXCC sur la bande',
    alert_cq_zone: 'Nouvelle zone CQ', alert_cq_zone_band: 'Nouvelle zone CQ sur la bande', alert_itu_zone: 'Nouvelle zone ITU', alert_itu_zone_band: 'Nouvelle zone ITU sur la bande',
    alert_grid: 'Nouveau locator', alert_grid_band: 'Nouveau locator sur la bande', alert_my_call: 'Mon indicatif',
    alert_wanted: 'Indicatifs, locators, préfixes et appels dirigés recherchés', alert_dx_call: 'Indicatif DX ou Locator DX dans le message', alert_cq: 'CQ dans le message',
    alert_wanted_tip: 'Indicatifs, locators, préfixes et appels dirigés recherchés. Cette catégorie utilise les entrées de "Mettre en orange" et "Mettre en bleu".',
    test_alerts: 'Test', test_alerts_tip: "Tester les sons d'alerte.",
    alert_note_1: 'Les alertes sont jouées sur le périphérique audio par défaut (en général les haut-parleurs du PC).',
    alert_note_2: 'Le poste ne doit PAS être relié par le périphérique par défaut : ft-station ne joue pas les alertes sur le périphérique de sortie du poste.',
    alert_note_3: "Réglez utilement l'onglet Couleurs, pour voir quel message a déclenché l'alerte.",
    alert_note_4: '"Indicatifs, locators, préfixes et appels dirigés recherchés" utilise les entrées de "Mettre en orange" et "Mettre en bleu".',
    alert_note_page: "Cette page les joue aussi tant qu'elle est ouverte sur un autre ordinateur que celui du programme.",
    new_alerts_tip: 'Si une station en CQ correspond à la sélection, un son est joué et ses détails sont ajoutés au journal des alertes.',
    custom_alerts: 'Alertes personnalisées',
    custom_alerts_tip: "Définissez ici vos propres critères d'alerte.\nLes textes séparés par des virgules sont comparés aux stations en CQ.\nCe peut être des préfixes, des suffixes ou des indicatifs entiers.\nExemple : SP,SQ,HF,SQ9FVE,FVE",
    alerts_log: 'Journal des alertes', alerts_log_tip: "Tout l'historique des alertes s'affiche ici.",
    prefixes_tab: 'Préfixes', new_on_band: 'Nouveau sur la bande', new_any: 'Nouveau',
    new_on_band_tip: "Seules les stations dont l'Indicatif/DXCC/Continent... est nouveau sur la bande apparaîtront dans Activité de la bande",
    new_any_tip: "Seules les stations dont l'Indicatif/DXCC/Continent... est nouveau apparaîtront dans Activité de la bande",
    news_call: 'Indicatif', news_dxcc: 'DXCC', news_continent: 'Continent', news_grid: 'Locator', news_cq_zone: 'Zone CQ', news_itu_zone: 'Zone ITU',
    min_signal: 'Signal min', min_signal_tip: "N'afficher que les stations plus fortes que... À -30, désactivé.",
    prefix_filter: 'Filtre de préfixes :',
    prefix_filter_tip: 'Règle le filtrage des préfixes\n- Arrêt : pas de filtrage\n- Exclure : exclure les préfixes de la liste\n- Inclure : seulement les préfixes de la liste',
    mode_off: 'Arrêt', mode_include: 'Inclure', mode_exclude: 'Exclure', mode_show_only: 'Afficher seulement', mode_prefer: 'Préférer',
    prefix_lines: 'Préfixes par bande :',
    prefix_lines_tip: "Liste des préfixes et DXCC à inclure ou exclure dans Activité de la bande.\nPréfixes ou noms DXCC en anglais (précédés de '+').\nChaque ligne contient les entrées d'une bande.\nExemple :\n80m:SP,GB,DE\n40m:+poland,+england,+germany",
    cq_dx_from: 'Ignorer CQ DX de :', cq_dx_from_tip: 'Ignore les stations de votre continent qui lancent CQ DX.',
    cq_targets: 'Cibles de CQ',
    cq_targets_tip: 'Vous pouvez inclure ou exclure ici des cibles de CQ, par ex. CQ EU, CQ SP, etc.\nAvec "Afficher seulement", seules les stations dont la cible de CQ correspond sont affichées.\nAvec "Préférer", les cibles correspondantes passent avant les autres décodages.',
    cq_target_list_tip: 'Liste de cibles de CQ séparées par des virgules.\nExemple : NA,AS,JA,TEST,VK',
    filter_callers: 'Appliquer le filtrage aux stations qui nous appellent',
    filter_callers_tip: 'En CQ, vérifie que la station qui répond passe notre filtrage.\nSinon, le programme ne lui répond pas automatiquement.',
    auto_call_turn: 'Appel auto #', auto_cq_turn: 'CQ auto #',
    alternate: 'CQ auto alterne pair/impair',
    alternate_tip: 'Avec le changement de mode activé, alterne Tx pair/impair au début de chaque cycle CQ auto.',
    treat_73: 'Traiter les 73 comme des CQ',
    treat_73_tip: 'Avec "CQ seuls", inclut les stations qui envoient 73/RR73. Appel auto les appelle comme pour un CQ.',
    priority: 'Priorité :',
    priority_tip: "Qui Appel auto appelle en premier. Nouveau pays d'abord : un nouveau pays, puis un nouveau carré, puis la plus lointaine, puis la plus forte. Dernier décodé : la dernière station décodée. Force du signal : la plus forte. Distance : la plus lointaine.",
    new_country_first: "Nouveau pays d'abord", last_decoded: 'Dernier décodé',
    strongest: 'Force du signal', farthest: 'Distance',
    mode_switch_label: 'MS %1/%2',
    ignore_list: 'Liste des ignorés', permanent_ignore: 'Liste permanente des ignorés :',
    permanent_ignore_tip: 'Ces indicatifs entrent dans la liste des ignorés au démarrage, avec « Vider » et dès leur ajout ici.',
    reset_interval: 'Intervalle de remise à zéro de la liste, minutes :',
    generate: 'Générer msgs std', generate_tip: "Générer les messages standard d'un QSO minimal",
    next: 'Suivant', next_tip: 'Mettre en attente le prochain message Tx', next_tx: 'Suivant %1',
    send_next_tip: 'Envoyer ce message au prochain intervalle Tx',
    now: 'Maint.', now_tip: 'Passer MAINTENANT à ce message Tx',
    free_text_tip: 'Saisissez un texte libre (13 caractères au plus)\nou choisissez une macro dans la liste déroulante.\nENTRÉE ajoute le texte actuel à la liste\ndes macros. Elle se modifie dans Réglages (F2).',
    tx1_double_tip: "Double-clic pour utiliser ou non le message Tx1 au début d'un QSO",
    tx4_double_tip: "Double-clic pour alterner entre RRR et RR73 dans Tx4\nRR73 ne doit servir que si l'on est assez sûr qu'aucune répétition ne sera nécessaire",
    tx5_double_tip: 'Double-clic pour revenir au message 73 standard',
    tx5_right_tip: 'Clic droit pour conserver le texte libre de Tx5',
    tx_macros: 'Macros Tx', tx_macros_tip: "Textes libres préparés à l'avance", new_macro: 'Nouvelle macro',
    tx5_macros: 'Macros de Tx5',
    add: 'Ajouter', delete: 'Supprimer',
    country_filter: 'Filtre de pays :', decodes_hidden: 'Décodages masqués :',
    qsos_sent: 'QSO envoyés :', reset_counters: 'Remettre les compteurs à zéro', lookup: 'Chercher', qrz_lookup: 'Chercher sur QRZ.com',
    open_hint: 'Un dossier de fichiers « Tout enregistrer » de WSJT-X, ou un fichier .wav, sur la machine où tourne le programme.',
    realtime: "Au rythme de l'air, cascade comprise",
    cancel: 'Annuler', play: 'Lire', ok: 'OK',
    log_confirm: 'Cliquez sur OK pour confirmer le QSO suivant :',
    log_call: 'Indicatif', log_start: 'Début', log_end: 'Fin',
    log_time_tip: 'UTC : jour/mois/année heures:minutes:secondes',
    log_freq_tip: "La fréquence d'émission, MHz",
    rpt_sent: 'Rpt envoyé', rpt_rcvd: 'Rpt reçu', log_grid: 'Locator', log_name: 'Nom',
    tx_power: 'Puissance Tx', retain: 'Conserver', comments: 'Commentaires', log_pick: 'QSO',
    log_no_call: 'Attention : le champ Indicatif DX est vide.',
    log_bad_time: '%1 : jour/mois/année heures:minutes:secondes, UTC.',
    log_bad_freq: "Bande : la fréquence d'émission, en MHz.",
    log_bad_grid: 'Locator : quatre ou six caractères, ou aucun.',
    log_logged: '%1 est déjà dans le log : OK écrit le QSO une fois de plus.',
    log_logged_waiting: '%1 est déjà dans le log et partira vers le site dès que sa page se connectera : OK écrit le QSO une fois de plus.',
    log_complete: "L'échange est complet : les deux reports sont passés.",
    log_no_report: "L'échange n'est pas complet : leur report n'est pas arrivé.",
    log_not_sent: "L'échange n'est pas complet : notre report n'est pas parti.",
    log_not_acked: "L'échange n'est pas complet : ils n'ont pas confirmé notre report.",
    log_not_rogered: "L'échange n'est pas complet : nous n'avons pas confirmé leur report.",
    general: 'Général', station_details: 'Détails de la station', my_call: 'Mon indicatif :', my_grid: 'Mon locator :',
    display: 'Affichage', blank_line: 'Ligne vide entre les périodes de décodage',
    blank_line_tip: 'Insérer une ligne de séparation entre les périodes dans Activité de la bande.',
    blank_line_time: "Ligne vide avec l'heure",
    blank_line_time_tip: "Afficher la ligne de séparation avec l'heure de la période décodée.",
    principal_prefix: 'Afficher le préfixe principal au lieu du nom du pays',
    behavior: 'Comportement', rr73: 'RR73 plutôt que RRR',
    tx_qsy_allowed: "Autoriser le changement de fréquence Tx pendant l'émission",
    tx_qsy_allowed_tip: "Certains postes ne traitent pas les commandes CAT pendant l'émission. En split, il peut alors falloir décocher cette option.",
    quick_call: 'Le double-clic sur un indicatif active la Tx', quick_call_tip: "Mode d'émission automatique.",
    clock_group: 'Horloge',
    clock_sync: "Prendre l'heure de serveurs de temps (SNTP)",
    clock_sync_tip: "FT8 et FT4 demandent une horloge à moins d'une seconde de l'UTC. Le programme interroge les serveurs toutes les 15 minutes et tient sa propre heure : les périodes, l'émission, le log. L'horloge de l'ordinateur n'est pas modifiée, donc aucun droit d'administrateur n'est requis.",
    time_servers: 'Serveurs de temps :',
    time_servers_tip: "Noms de serveurs NTP, avec :port si ce n'est pas 123 ; plusieurs sont séparés par des espaces. Le plus rapide à répondre est retenu.",
    clock_label: 'Horloge %1 s', clock_tip: "UTC selon %1 : %2 s par rapport à l'horloge de l'ordinateur",
    clock_asking: 'Horloge : interrogation', clock_no_server: 'Horloge : aucun serveur',
    tx_watchdog: 'Chien de garde Tx, minutes :', watchdog_off: '0 : désactivé',
    watchdog_label: 'WD:%1m', runaway: 'Chien de garde Tx expiré',
    tune_watchdog: 'Chien de garde accord, secondes :',
    audio: 'Audio', soundcard: 'Carte son', input: 'Entrée :', output: 'Sortie :', channel: 'Canal :',
    mono: 'Mono', left: 'Gauche', right: 'Droite', tx_level: 'Niveau Tx, dB :',
    system_default: 'Par défaut du système',
    save_directory: "Dossier d'enregistrement", location: 'Lieu :',
    radio: 'Radio', rig: 'Poste :', rig_none: 'Aucun', cat_control: 'Commande CAT',
    host: 'Hôte :', port: 'Port :', rig_mode_none: 'Ne pas changer',
    split_operation: 'Trafic en split', split_none: 'Aucun', split_none_tip: 'Ne pas utiliser le split (déconseillé).',
    split_rig: 'Poste', split_rig_tip: 'Utiliser les VFO A+B pour le split (fonctionne avec beaucoup de postes, mais occupe les deux VFO).',
    split_fake_it: 'Simulé',
    split_fake_it_tip: "N'utiliser que le VFO A pour le split (le programme change temporairement la fréquence du poste pendant l'émission).",
    rig_data: 'Données du poste', pwr_and_swr: 'Lire et afficher PWR et ROS',
    pwr_and_swr_tip: "Lit et affiche la puissance et le ROS du poste en émission. L'ALC aussi, si le poste la lit ; ce qu'il ne peut pas lire n'est pas affiché.",
    halt_swr: 'Arrêter Tx si ROS > 2,5', halt_swr_tip: "Arrête immédiatement l'émission quand le ROS dépasse 2,5.",
    poll_interval: "Intervalle d'interrogation :", poll_suffix: 's',
    poll_interval_tip: "Intervalle d'interrogation du poste. Plus il est long, plus les changements sur le poste sont détectés tard.",
    serial_port: 'Port série :', serial_port_tip: 'Port série utilisé pour la commande CAT.',
    network_server: 'Serveur réseau :',
    network_server_tip: "Nom d'hôte et port facultatifs du service réseau.\nLaisser vide pour une valeur adaptée à cette machine.\nFormats :\n\thôte:port\n\tadresse-IPv4:port\n\t[adresse-IPv6]:port",
    usb_device: 'Périphérique USB :',
    usb_device_tip: 'Identification facultative du périphérique.\nLaisser vide pour une valeur adaptée au poste.\nFormat :\n\t[VID[:PID[:VENDOR[:PRODUCT]]]]',
    serial_port_parameters: 'Paramètres du port série', baud_rate: 'Vitesse (bauds) :',
    baud_rate_tip: 'Débit du port série, qui doit correspondre au réglage du poste.',
    data_bits: 'Bits de données', data_bits_tip: "Nombre de bits de données de l'interface CAT du poste (en général huit).",
    default_value: 'Par défaut', seven: 'Sept', eight: 'Huit',
    stop_bits: "Bits d'arrêt", stop_bits_tip: "Nombre de bits d'arrêt de l'interface CAT du poste (voir son manuel).",
    one: 'Un', two: 'Deux',
    handshake: 'Contrôle de flux', handshake_tip: 'Contrôle de flux entre cet ordinateur et l\'interface CAT du poste (en général "Aucun", mais certains demandent "Matériel").',
    handshake_none: 'Aucun', hardware: 'Matériel',
    force_control_lines: 'Forcer les lignes de contrôle', force_control_lines_tip: 'Réglage particulier des lignes de contrôle du port CAT.',
    high: 'Haut', low: 'Bas',
    test_cat: 'Tester CAT',
    test_cat_tip: 'Essaie de se connecter au poste avec ces réglages. Le bouton devient vert si la connexion réussit, rouge en cas de problème.',
    test_ptt: 'Tester PTT',
    test_ptt_tip: "Essaie d'activer l'émetteur.\nCliquez à nouveau pour le couper. Normalement aucune\npuissance ne doit sortir, car aucun son n'est produit.\nVérifiez que les indications Tx du poste et de\nl'interface sont celles attendues.",
    ptt_method: 'Méthode PTT',
    vox_tip: "Pas de commande PTT : le VOX du poste déclenche l'émetteur. À utiliser sans interface radio.",
    dtr_tip: "Utilise la ligne DTR RS-232 pour commander le PTT ; il faut un matériel adapté. Certaines interfaces du commerce emploient aussi cette méthode. On peut utiliser la ligne DTR du port série CAT ou celle d'un autre port série.",
    cat_tip: "Certains postes acceptent le PTT par commande CAT ;\nchoisissez cette option si c'est le cas du vôtre et si\nvous n'avez pas d'autre interface pour le PTT.",
    rts_tip: "Utilise la ligne RTS RS-232 pour commander le PTT ; il faut un matériel adapté. Certaines interfaces du commerce emploient aussi cette méthode. On peut utiliser la ligne RTS du port série CAT ou celle d'un autre port série. Indisponible sur le port CAT quand il utilise le contrôle de flux matériel.",
    ptt_port_tip: 'Port série RS-232 utilisé pour le PTT ; disponible quand DTR ou RTS est choisi ci-dessus. Ce peut être le même que celui de la commande CAT.',
    the_cat_port: 'le port CAT',
    audio_source: "Source audio d'émission",
    audio_source_tip: "Certains postes choisissent l'entrée audio par commande CAT ;\nce réglage indique quelle entrée sera utilisée\n(si elle existe, Rear/Data est en général la meilleure).",
    hamlib_library: 'Bibliothèque Hamlib :',
    hamlib_library_tip: 'Où se trouve la bibliothèque Hamlib. Vide : celle installée par Mettre à jour Hamlib, sinon celle du système ; celle de WSJT-X convient (libhamlib-4.dll dans son dossier bin sous Windows).',
    hamlib_missing: 'Pas de bibliothèque Hamlib (%1) : seulement Hamlib NET rigctl et VOX.',
    hamlib_missing_omnirig: 'Pas de bibliothèque Hamlib (%1) : seulement Hamlib NET rigctl, OmniRig et VOX.',
    in_use: 'Utilisée :',
    update_hamlib: 'Mettre à jour Hamlib',
    update_hamlib_tip: 'Télécharge Hamlib %1, la version essayée avec ce programme, depuis les publications de Hamlib et la vérifie par son SHA256. Elle sert dès le prochain démarrage du programme, tant que Bibliothèque Hamlib est vide ; la bibliothèque actuelle reste où elle est.',
    revert_update: 'Annuler la mise à jour',
    revert_update_tip: 'Revenir, dès le prochain démarrage du programme, à la bibliothèque que la mise à jour a remplacée.',
    backed_up: 'Sauvegardée :',
    backed_up_none: 'aucune',
    downloading: 'Téléchargement…',
    after_restart: 'Utilisée dès le prochain démarrage du programme.',
    colors: 'Couleurs', decode_highlighting: 'Mise en évidence des décodages',
    kind_cq: 'CQ dans le message', kind_my_call: 'Mon indicatif dans le message', kind_tx: 'Message émis',
    kind_dxcc: 'Nouveau DXCC', kind_dxcc_band: 'Nouveau DXCC sur la bande',
    kind_grid: 'Nouveau locator', kind_grid_band: 'Nouveau locator sur la bande',
    kind_call: 'Nouvel indicatif', kind_call_band: 'Nouvel indicatif sur la bande',
    kind_continent: 'Nouveau continent', kind_continent_band: 'Nouveau continent sur la bande',
    kind_cq_zone: 'Nouvelle zone CQ', kind_cq_zone_band: 'Nouvelle zone CQ sur la bande',
    kind_itu_zone: 'Nouvelle zone ITU', kind_itu_zone_band: 'Nouvelle zone ITU sur la bande',
    fg_unset: 'sans couleur de texte', bg_unset: 'sans couleur de fond',
    highlighting_tip: "Activez ou désactivez avec les cases ; clic droit sur un élément pour changer ou retirer la couleur du texte ou du fond, ou le réinitialiser. Glissez les éléments pour changer leur priorité : plus haut, plus prioritaire.\n\nChaque couleur de texte ou de fond peut être définie ou non ; non définie, ce type ne l'attribue pas et des éléments moins prioritaires peuvent s'appliquer.",
    foreground_color: 'Couleur du texte ...', unset_foreground: 'Retirer la couleur du texte',
    background_color: 'Couleur du fond ...', unset_background: 'Retirer la couleur du fond',
    reset_item: 'Réinitialiser cet élément',
    reset_1: 'Réinitialiser la mise en évidence : défaut 1', reset_2: 'Réinitialiser la mise en évidence : défaut 2',
    reset_tip: 'Ramène tous les éléments ci-dessus aux valeurs et priorités par défaut.',
    rescan_log: 'Relire le log ADIF', rescan_log_tip: 'Relit le log ADIF pour savoir ce qui est déjà contacté',
    by_mode: 'Mettre en évidence par mode', by_mode_tip: 'Signaler les nouvelles entités DXCC, carrés et indicatifs pour chaque mode.',
    only_fields: 'Seulement les champs de locator', only_fields_tip: 'Ne mettre en évidence que les locators de champs non contactés',
    wae: 'Inclure les entités WAE supplémentaires', also_73: 'Mettre aussi en évidence les messages avec 73 ou RR73',
    highlight_orange: 'Mettre en orange :', highlight_blue: 'Mettre en bleu :',
    highlight_orange_tip: "Met en évidence des indicatifs ou locators sur fond orange. Ils sont séparés par des virgules, et chaque indicatif doit être suivi d'une virgule.\nUn préfixe de deux ou trois caractères se termine par un point-virgule (SP;), et une cible de CQ se place entre virgules (,EU,).",
    highlight_blue_tip: "Met en évidence des indicatifs ou locators sur fond bleu. Ils sont séparés par des virgules, et chaque indicatif doit être suivi d'une virgule.\nUn préfixe de deux ou trois caractères se termine par un point-virgule (SP;), et une cible de CQ se place entre virgules (,EU,).",
    advanced: 'Avancé', decoding: 'Décodage', depth: 'Phase rapide :', preset: 'Arrière-plan :',
    fast: 'Rapide', normal: 'Normal', deep: 'Profond',
    economy: 'Économe', recommended: 'Recommandé', maximum: 'Maximum',
    band_from: 'De, Hz :', band_to: 'À, Hz :',
    reporting: 'Rapports', network_services: 'Services réseau',
    psk: 'Activer les rapports à PSK Reporter', antenna: 'Antenne :',
    udp_group: 'Serveur UDP', udp_server: 'Serveur UDP :', udp_port: 'Numéro de port du serveur UDP :',
    accept_udp: 'Accepter les requêtes UDP',
    secondary_udp: 'Serveur UDP secondaire', adif_broadcast_enabled: 'Activer la diffusion ADIF des contacts notés',
    server_name: 'Nom ou adresse IP du serveur :', server_port: 'Numéro de port du serveur :',
    web_group: 'Interface web', web_lan: 'Ouvrir cette page au réseau local',
    web_lan_hint: "La ligne d'état montre alors l'adresse pour les autres appareils. Qui ouvre la page commande la station, émission comprise.",
    web_lan_tip: "Arrêt : la page n'est servie qu'à cette machine. Marche : aussi à celles du réseau local, à l'adresse de cette machine et au même port. Lancé avec --listen, le programme utilise l'adresse indiquée là et ceci ne change rien. La version fenêtre ne sert la page que tant que ceci est activé.",
    web_names: 'Noms sur le réseau :',
    web_names_tip: "Noms par lesquels la page s'ouvre en plus de l'adresse de cette machine, comme celui donné par un proxy du réseau (ft.lan) ; plusieurs sont séparés par des espaces. Sous un nom absent d'ici, la page ne s'ouvre pas, afin qu'un site d'internet ne puisse atteindre la station sous un nom à lui.",
    filter_tab: 'Filtre de pays', country_filter_group: 'Filtre de pays',
    filter_exclude: 'Exclure : masquer les pays exclus et ne jamais les contacter',
    filter_hunt: "Recherchés : n'afficher que les pays recherchés",
    filter_continents: 'Seulement les continents :',
    continents: ['Afrique', 'Antarctique', 'Asie', 'Europe', 'Am. du Nord', 'Océanie', 'Am. du Sud'],
    filter_explained: "Décide par entité DXCC, non par comparaison de texte. Un pays est sur une seule liste au plus. Un pays exclu est masqué dans Activité de la bande et Fréquence Rx, n'est pas transmis aux autres programmes par UDP et n'est pas contacté : le séquenceur ne lui répond pas, quoi qu'il envoie, il n'entre pas dans Indicatif DX et aucun message ne lui est envoyé. Ses stations sont exclues où qu'elles soient, d'après leur indicatif d'origine : si les États-Unis sont exclus, DL/K1ABC en Allemagne et K1ABC/MM en mer le sont aussi. Recherchés n'affiche que les pays recherchés et passe en premier : une fois coupé, les exclusions masquent ce qu'elles masquaient. Recherchés et les continents ne font que masquer, d'après le lieu d'où trafique la station : le séquenceur n'entame rien avec une station ainsi masquée, un QSO en cours continue, et on peut encore l'appeler à la main. Ils masquent aussi un décodage dont le pays ne peut être établi : texte libre ou indicatif <...> non résolu.",
    find_country: 'Tapez pour trouver un pays…',
    show_all: 'Tous', show_excluded: 'Exclus : %1', show_wanted: 'Recherchés : %1',
    untick_shown: 'Décocher les affichés',
    col_exclude: 'Exclure', col_hunt: 'Recherché', col_country: 'Pays',
    exclude_country: 'Exclure : %1', hunt_country: 'Recherché : %1',
    not_in_cty: '%1 — absent de cty.dat',
    no_cty: "Il n'y a pas de cty.dat, donc aucun pays à cocher, et le filtre ne peut pas les distinguer.",
    hunt_empty: "Recherchés ne fait rien tant qu'aucun pays n'est coché.",
    quick_exclude: 'Exclure (%1)',
    quick_exclude_tip: 'Masquer les pays exclus et ne jamais les contacter. Les listes sont dans Réglages, Filtre de pays.',
    quick_hunt: 'Recherchés (%1)',
    quick_hunt_tip: "N'afficher que les pays recherchés. Coupé, il laisse les exclusions telles quelles.",
    quick_continents: 'Continents :',
    quick_continents_tip: "N'afficher que les continents enfoncés ; si aucun ne l'est, tous.",
    site_tab: 'Site de diplômes', callbook_tab: 'Callbook', automation_tab: 'Automatisation', site_enabled: 'Envoyer les QSO notés à uahamaward.com',
    websocket_port: 'Port WebSocket :',
    language_tab: 'Langue', language: "Langue de l'interface :",
    off: 'désactivé',
    qrz_user: 'Utilisateur QRZ.com :', password: 'Mot de passe :',
    config_dir: 'Les réglages, le log et cty.dat sont dans %1',
    receiving: 'Réception', playback: 'Lecture des enregistrements', monitor_off: "Pas d'écoute",
    tx_status: 'Tx : %1', last_tx: 'Dernière Tx : %1', simulated: '(un enregistrement : rien ne part)',
    rig_none_status: 'Poste : aucun', rig_connected: 'Poste : %1 MHz', rig_off: 'Poste : pas de connexion',
    clipping: 'saturation %1 %',
    filter_status: 'Filtre : %1 (%2 masqués)',
    status_hunting: 'recherchés %1', status_excluding: 'exclus %1',
    site_connected: 'UaHam : connecté, %1 envoyés', site_waiting: 'UaHam : en attente sur %1', site_unsent: ', %1 pas encore envoyés',
    connected_on_port: 'connecté sur le port %1', waiting_on_port: "en attente d'un navigateur sur le port %1",
    site_error: 'erreur : %1',
    add_qrz: "Ajoutez un compte QRZ.com dans Réglages → Callbook pour voir qui c'est.",
    open_qrz: 'Ouvrir sur qrz.com', qrz_failed: 'QRZ.com : %1',
    logged: 'QSO avec %1 noté', logged_simulated: 'QSO avec %1 complet (un enregistrement : non noté)',
    playback_done: 'Enregistrements lus',
    new_entity: 'nouveau pays', new_square: 'nouveau carré', worked_before: 'déjà contacté',
    cq_elsewhere: "un CQ pour d'autres", background_wave: 'trouvé après le délai de réponse',
    low_confidence: 'trouvé en supposant une partie connue, et correspond mal au signal',
    doubt_square: "le carré n'est pas dans le pays de l'indicatif : très probablement, personne n'a envoyé ceci",
    doubt_no_country: "aucun pays n'a cet indicatif : très probablement, personne n'a envoyé ceci",
    doubt_hash_square: "un carré d'un indicatif entendu seulement comme hash : très probablement, personne n'a envoyé ceci",
    doubt_rover: "un rover, /R, participe à des concours VHF, pas sur cette bande : très probablement, personne n'a envoyé ceci",
    doubt_free_text: "texte libre de treize caractères sans espace : très probablement, personne n'a envoyé ceci",
    doubt_telemetry: "de la télémétrie, presque jamais envoyée sur l'air : très probablement, personne n'a envoyé ceci",
    doubt_contest: "un échange de concours d'un indicatif jamais entendu autrement : hors concours, très probablement, personne n'a envoyé ceci",
    doubt_hash_fox: "un message de DXpédition d'un Fox entendu seulement comme hash : très probablement, personne n'a envoyé ceci",
    set_call: 'Indiquez Mon indicatif et Mon locator dans Réglages.',
  },
  pl: {
    offline: 'Brak połączenia z programem. Ponawiam próbę…',
    mode: 'Tryb', band: 'Pasmo', mhz: 'MHz', hz: 'Hz',
    open_recordings: 'Otwórz nagrania…', settings: 'Ustawienia',
    select: 'Wybierz', select_tip: 'Wybierz wśród folderów komputera, na którym działa program.',
    up: 'W górę', up_tip: 'Folder, w którym jest ten', places: 'Miejsca', look_in: 'Szukaj w:',
    file: 'Plik', view_menu: 'Widok', decode_menu: 'Dekoduj', settings_menu: 'Ustawienia…',
    delete_saved: 'Usuń wszystkie zapisane pliki *.wav i *.c2', confirm_delete: 'Potwierdź usunięcie',
    delete_saved_ask: 'Czy na pewno usunąć wszystkie pliki *.wav i *.c2 z "%1"?',
    delete_saved_note: 'Usuwane są tylko nagrania utworzone przez "Zapisz": inne pliki zostają.',
    yes: 'Tak', no: 'Nie',
    enable_ap: 'Włącz AP',
    wide_graph: 'Wide Graph', wide_graph_tip: 'Pokazuje wodospad',
    dark_style: 'Ciemny wygląd',
    agcc: 'AGCc',
    agcc_tip: 'Kompensacja ARW: wyrównuje wzmocnienie odbiornika na początku każdego okresu. Dla odbiornika z włączoną ARW.',
    save_menu: 'Zapisz', save_none: 'Brak', save_decoded: 'Zapisz zdekodowane', save_all: 'Zapisz wszystko',
    remove_after_30_days: 'Usuwaj zapisane pliki po 30 dniach',
    all_txt_one: 'Nie dziel ALL.TXT', all_txt_yearly: 'Dziel ALL.TXT co rok',
    all_txt_monthly: 'Dziel ALL.TXT co miesiąc', all_txt_off: 'Nie zapisuj ALL.TXT',
    help_menu: 'Pomoc', about: 'O programie FT Station', author_role: 'Inżynier oprogramowania',
    disclaimer: 'FT Station jest udostępniany bez żadnej gwarancji. Używasz go na własne ryzyko: autor nie odpowiada za żadne szkody wynikłe z jego używania.',
    band_activity: 'Aktywność na paśmie', rx_frequency: 'Częstotliwość Rx', number: '#', message: 'Wiadomość',
    controls: 'Regulacja', start: 'Start', start_tip: 'Częstotliwość na lewym brzegu wodospadu',
    bins_per_pixel: 'Biny/piksel', bins_per_pixel_tip: 'Współczynnik kompresji skali częstotliwości',
    n_avg: 'N śr.', n_avg_tip: 'Liczba uśrednianych FFT (reguluje szybkość wodospadu)',
    palette: 'Paleta', palette_tip: 'Wybierz paletę wodospadu',
    flatten: 'Wyrównaj', flatten_tip: 'Wyrównuje linię bazową widma w dekodowanym paśmie.',
    gain: 'Wzmocnienie', gain_tip: 'Wzmocnienie wodospadu', zero: 'Zero', zero_tip: 'Zero wodospadu',
    time_stamp: 'Znacznik czasu', time_stamp_tip: 'Położenie znacznika czasu nad linią każdego okresu',
    stamp_off: 'Wył.', stamp_left: 'Lewy', stamp_right: 'Prawy', wf_bars: 'Paski', wf_freq: 'Częst.',
    spec_current: 'Bieżące', spec_cumulative: 'Skumulowane', spec_linear_avg: 'Śr. liniowa', spec_tip: 'Wybierz dane wyświetlanego widma',
    smooth: 'Wygładź', smooth_tip: 'Wygładzanie widma średniej liniowej',
    spec_percent: 'Widmo', spec_percent_tip: 'Ustawia, jaką część okna zajmuje widmo.',
    spec_gain: 'Wzmocnienie widma', spec_zero: 'Zero widma',
    log_qso: 'Zapisz QSO',
    log_qso_tip: 'Zapisuje QSO do logu: okno pokazuje, co zostanie wpisane, a OK to zapisuje.',
    monitor: 'Monitor', erase: 'Wyczyść', enable_tx: 'Włącz Tx', halt_tx: 'Zatrzymaj Tx',
    stop: 'Stop', stop_tip: 'Zakończ odbiór albo odtwarzanie nagrań.',
    tune: 'Strojenie', tune_tip: 'Włącz lub wyłącz czysty ton Tx', seconds_left: '%1 s',
    pwr: 'Pwr', pwr_tip: 'Cyfrowe wzmocnienie nadawania %1 dB',
    erase_tip: 'Czyści prawe okno. Dwuklik czyści oba okna.',
    decode: 'Dekoduj', decode_tip: 'Dekoduj ostatni okres Rx na częstotliwości QSO',
    auto_cq: 'Auto CQ', auto_call: 'Auto wołanie', auto_queue: 'Auto kolejka',
    dx_call: 'Znak DX', dx_grid: 'Lokator DX', reports: 'Raporty', sent_rcvd: 'wysł. %1, odebr. %2',
    bearing: 'Az: %1   %2 km',
    lookup_tip: 'Szukaj znaku w bazie.\nPrawy przycisk szuka znaku na QRZ.com.',
    add_tip: 'Dodaj znak i lokator do bazy.\nPrawy przycisk szuka znaku na hamqth.com.',
    add_to_call3: 'Dodaj do CALL3.TXT', call3_replace: '%1\njest już w CALL3.TXT, zastąpić?',
    dx_call_tip: 'Znak stacji, z którą chcesz pracować', dx_grid_tip: 'Lokator stacji, z którą chcesz pracować',
    report: 'Raport', db: 'dB',
    report_tip: 'Raport sygnału: stosunek sygnału do szumu w paśmie odniesienia 2500 Hz (dB).',
    meter_power: 'PWR', meter_power_tip: 'Moc wyjściowa według radia, względem jego pełnej mocy.',
    meter_swr: 'SWR', meter_swr_tip: 'SWR według radia: żółty powyżej 1,5, czerwony powyżej 2.',
    meter_alc: 'ALC',
    meter_alc_tip: 'ALC według radia; w FT8 lepiej, by nie działało. Skala zależy od radia: zwykle od 0 do 1, w TS-480 od 0 do 5.',
    callers: 'Wołający', next_caller: 'Następny wołający', next_caller_tip: 'Odpowiedz pierwszej stacji czekającej w kolejce',
    caller_tip: 'Dwuklik: odpowiedz tej stacji',
    caller_calling: 'woła', caller_working: 'w QSO', caller_postponed: 'odłożony',
    caller_back: 'wrócił', caller_back_roger: 'wrócił, czeka na RR73', caller_logged: 'w logu', caller_gone: 'zniknął', caller_gone_tried: 'zniknął, bez odpowiedzi',
    pounce: 'Zasadzka',
    cq_only: 'Tylko CQ', cq_only_tip: 'Tylko wiadomości CQ.',
    cq_73: 'CQ/73', cq_73_tip: 'Tylko wiadomości CQ lub 73.',
    pounce_tip: 'Gdy ta opcja jest włączona, a w polu Znak DX jest znak, stacja zostanie zawołana, gdy tylko będzie słychać jej CQ lub 73. Włącz Tx musi być aktywne: do tego czasu nic nie zostanie nadane.',
    hold_tx: 'Trzymaj częst. Tx', tx_first: 'Tx parzyste/1.',
    hound_button_tip: 'Włącz lub wyłącz tryb Hound FT8.',
    rx_all_freqs: 'Rx wszystkie częst.', rx_all_freqs_tip: 'Dekoduj też innych Houndów wołających powyżej 1000 Hz audio',
    hound: 'Hound', hound_tip: 'Tryb DXpedycji FT8: operator Hound woła stację DX.',
    hound_watchdog_label: 'HWD:%1m', special_activity: 'Specjalna aktywność',
    call_info: 'Dane znaku',
    heard_by_tab: 'Słyszą mnie', heard_by_ask: 'Pytaj PSK Reporter',
    heard_by_ask_tip: 'Co pięć minut podczas nadawania i przez dziesięć minut po nim pyta pskreporter.info, kto słyszał twój znak. Wysyłany jest tylko znak. Stacje, które odpowiadają ci na paśmie, pojawiają się tu i bez tego.',
    heard_by_setting: 'Pytaj PSK Reporter, kto mnie słyszy (karta "Słyszą mnie")', heard_by_asked: 'zapytano o %1 UTC',
    heard_by_none: 'Nikogo w ostatniej pół godzinie. Pojawiają się tu stacje, które odpowiadają ci na paśmie, a po zaznaczeniu pola także raporty PSK Reporter o tobie.',
    heard_by_summary: 'Stacje: %1, kraje: %2 w ostatnich 30 minutach', heard_by_farthest: '; najdalsza %1, %2 km',
    heard_balance: 'Słyszą cię na %1 dB względem tego, jak ty ich słyszysz (mediana; stacje: %2)',
    heard_weak: 'Słyszą cię o %1 dB gorzej, niż ty ich słyszysz (mediana; stacje: %2). Jeśli masz podobną moc, sprawdź poziom audio i ALC, antenę oraz SWR.',
    heard_by_columns: 'UTC|Znak|Kraj|Lokator|km|dB|Pasmo|Tx Hz|Przez', heard_by_air: 'na paśmie',
    ignore_tab: 'Ignoruj', ignored_stations: 'Ignorowane stacje',
    ignored_tip: 'Znak z tej listy, dodany przez Auto ignorowanie lub ręcznie, nie pojawia się w Aktywności na paśmie, chyba że cię woła, a automat mu nie odpowiada i go nie woła. Jeden znak w wierszu.',
    auto_ignore: 'Auto ignorowanie',
    auto_ignore_tip: 'Gdy podczas Auto wołania stacji upłynie czas strażnika Tx, stacja trafia na listę ignorowanych.',
    add_station: 'Dodaj stację', add_station_tip: 'Dodaj bieżący Znak DX do listy ignorowanych stacji.',
    add_to_perm_ignore: 'Ignoruj na stałe',
    add_to_perm_ignore_tip: 'Dodaj bieżącą listę ignorowanych do stałej w ustawieniach (tylko dodaje, nigdy nie usuwa).',
    clear: 'Wyczyść listę', clear_ignore_tip: 'Wyczyść listę ignorowanych stacji: zostanie na niej tylko lista stała.',
    ignore_station: 'Ignoruj stację', ignore_station_tip: 'Dodaj stację do tymczasowej listy ignorowanych.',
    others_tab: 'Inne', mode_switching: 'Przełączanie trybu', smart_mode_switching: 'Inteligentne przełączanie trybu',
    mode_switching_smart_tip: 'Auto wołanie przez tyle okresów bez nikogo do zawołania, potem Auto CQ przez tyle CQ bez odpowiedzi, i od nowa.\n\nLewy przycisk włącza lub wyłącza przełączanie trybu.\nPrawy przycisk włącza inteligentne przełączanie trybu.\nWyłącza ono Trzymaj częst. Tx na czas Auto wołania i szuka wolnej częstotliwości przed pierwszym Auto CQ.',
    mode_now: 'Przełącz teraz', mode_now_tip: 'Przejdź od razu z Auto CQ do Auto wołania.',
    free_freq_auto: 'Auto', free_freq_tip: 'Ustawia częstotliwość Tx automatycznie na podstawie aktywności na paśmie.',
    free_freq_after: 'Szukaj wolnej częst. po auto zmianie pasma/trybu', free_freq_wide: 'Szeroko (200-3000)', free_freq_narrow: 'Wąsko (500-2000)',
    free_freq_follow: 'Trzymaj Tx na cichej częstotliwości', free_freq_follow_tip: 'Gdy Tx jest włączone i nie trwa QSO, przenosi częstotliwość Tx w najcichsze miejsce twojej połówki minuty na wodospadzie, gdy na obecnej zrobi się o 10 dB głośniej. Nie działa z "Trzymaj częst. Tx". "Auto" też patrzy na wodospad tej połówki minuty.',
    free_freq_hint: 'Kliknięcie wybiera raz, teraz, a pasek stanu mówi co i dlaczego. Prawy przycisk włącza lub wyłącza "Trzymaj Tx na cichej częstotliwości": przycisk jest zielony, gdy jest włączone, a wtedy przy włączonym Tx i bez QSO częstotliwość Tx przenosi się sama, gdy na jej miejscu jest o 10 dB głośniej niż w najcichszym.',
    free_moved_waterfall: '%1: Tx z %2 na %3 Hz, najcichsze miejsce wodospadu w twojej połówce minuty',
    free_stays_waterfall: '%1: Tx zostaje na %2 Hz, w twojej połówce minuty nigdzie nie jest wyraźnie ciszej',
    free_moved_decodes: '%1: Tx z %2 na %3 Hz, z dala od dekodowań (twoja połówka minuty jeszcze niesłyszana)',
    free_stays_decodes: '%1: Tx zostaje na %2 Hz, brak dekodowań w pobliżu (twoja połówka minuty jeszcze niesłyszana)',
    free_none: '%1: brak wolnej częstotliwości Tx między %2 a %3 Hz',
    filtering: 'Filtrowanie',
    filtering_tip: 'Pomija w Aktywności na paśmie i w Auto wołaniu stacje odfiltrowane na kartach Filtrowanie i Prefiksy oraz przez Min. sygnał na karcie Inne. Stacja, która nas woła, i ta w QSO są widoczne zawsze.',
    alerts_tab: 'Alerty', enable_alerts: 'Włącz alerty dźwiękowe',
    enable_alerts_tip: 'Włącza lub wyłącza alerty dźwiękowe. Są odtwarzane na domyślnym urządzeniu audio, ale nie wtedy, gdy jest nim wyjście do radia.',
    audio_alerts: 'Alerty dźwiękowe',
    alert_continent: 'Nowy kontynent', alert_continent_band: 'Nowy kontynent na paśmie', alert_dxcc: 'Nowe DXCC', alert_dxcc_band: 'Nowe DXCC na paśmie',
    alert_cq_zone: 'Nowa strefa CQ', alert_cq_zone_band: 'Nowa strefa CQ na paśmie', alert_itu_zone: 'Nowa strefa ITU', alert_itu_zone_band: 'Nowa strefa ITU na paśmie',
    alert_grid: 'Nowy lokator', alert_grid_band: 'Nowy lokator na paśmie', alert_my_call: 'Mój znak',
    alert_wanted: 'Poszukiwane znaki, lokatory, prefiksy i wołania kierunkowe', alert_dx_call: 'Znak DX lub Lokator DX w wiadomości', alert_cq: 'CQ w wiadomości',
    alert_wanted_tip: 'Poszukiwane znaki, lokatory, prefiksy i wołania kierunkowe. Ten rodzaj używa wpisów z "Wyróżnij na pomarańczowo" i "Wyróżnij na niebiesko".',
    test_alerts: 'Test', test_alerts_tip: 'Wypróbuj dźwięki alertów.',
    alert_note_1: 'Alerty są odtwarzane na domyślnym urządzeniu audio (zwykle głośniki komputera).',
    alert_note_2: 'Radio NIE może być podłączone przez urządzenie domyślne: ft-station nie odtwarza alertów na urządzeniu wyjściowym radia.',
    alert_note_3: 'Ustaw sensownie kartę Kolory, aby widzieć, która wiadomość wywołała alert.',
    alert_note_4: '"Poszukiwane znaki, lokatory, prefiksy i wołania kierunkowe" używa wpisów z "Wyróżnij na pomarańczowo" i "Wyróżnij na niebiesko".',
    alert_note_page: 'Ta strona też je odtwarza, gdy jest otwarta na innym komputerze niż program.',
    new_alerts_tip: 'Gdy stacja wołająca CQ pasuje do wyboru, zabrzmi dźwięk, a jej dane trafią do dziennika alertów.',
    custom_alerts: 'Własne alerty',
    custom_alerts_tip: 'Tu można określić własne kryteria alertów.\nTeksty rozdzielone przecinkami są porównywane ze stacjami wołającymi CQ.\nMogą to być prefiksy, sufiksy lub całe znaki.\nPrzykład: SP,SQ,HF,SQ9FVE,FVE',
    alerts_log: 'Dziennik alertów', alerts_log_tip: 'Tu widać całą historię alertów.',
    prefixes_tab: 'Prefiksy', new_on_band: 'Nowe na paśmie', new_any: 'Nowe',
    new_on_band_tip: 'W Aktywności na paśmie będą tylko stacje z nowym na paśmie znakiem/DXCC/kontynentem...',
    new_any_tip: 'W Aktywności na paśmie będą tylko stacje z nowym znakiem/DXCC/kontynentem...',
    news_call: 'Znak', news_dxcc: 'DXCC', news_continent: 'Kontynent', news_grid: 'Lokator', news_cq_zone: 'Strefa CQ', news_itu_zone: 'Strefa ITU',
    min_signal: 'Min. sygnał', min_signal_tip: 'Pokazuj tylko stacje o sygnale silniejszym niż... Przy -30 wyłączone.',
    prefix_filter: 'Filtr prefiksów:',
    prefix_filter_tip: 'Steruje filtrem prefiksów\n- Wył.: bez filtra\n- Wyklucz: wyklucza prefiksy z listy\n- Uwzględnij: tylko prefiksy z listy',
    mode_off: 'Wył.', mode_include: 'Uwzględnij', mode_exclude: 'Wyklucz', mode_show_only: 'Pokaż tylko', mode_prefer: 'Preferuj',
    prefix_lines: 'Prefiksy według pasm:',
    prefix_lines_tip: "Lista prefiksów i DXCC uwzględnianych lub wykluczanych w Aktywności na paśmie.\nMożna podać prefiksy lub angielskie nazwy DXCC (poprzedzone znakiem '+').\nKażdy wiersz zawiera wpisy dla jednego pasma.\nPrzykład:\n80m:SP,GB,DE\n40m:+poland,+england,+germany",
    cq_dx_from: 'Ignoruj CQ DX z:', cq_dx_from_tip: 'Ignoruje stacje z twojego kontynentu wołające CQ DX.',
    cq_targets: 'Adresaci CQ',
    cq_targets_tip: 'Można tu uwzględnić lub wykluczyć określonych adresatów CQ, np. CQ EU, CQ SP itd.\nPrzy "Pokaż tylko" widać tylko stacje z pasującym adresatem CQ.\nPrzy "Preferuj" pasujący adresaci mają pierwszeństwo przed innymi.',
    cq_target_list_tip: 'Lista adresatów CQ rozdzielonych przecinkami.\nPrzykład: NA,AS,JA,TEST,VK',
    filter_callers: 'Stosuj filtry do stacji, które nas wołają',
    filter_callers_tip: 'Podczas wołania CQ sprawdza, czy odpowiadająca stacja przeszła przez filtr.\nJeśli nie, program nie odpowie jej automatycznie.',
    auto_call_turn: 'Auto wołanie #', auto_cq_turn: 'Auto CQ #',
    alternate: 'Auto CQ na zmianę parzyste/nieparzyste',
    alternate_tip: 'Przy włączonym przełączaniu trybu zmienia Tx parzyste/nieparzyste na początku każdego cyklu Auto CQ.',
    treat_73: 'Traktuj 73 jak CQ',
    treat_73_tip: 'Przy "Tylko CQ" uwzględnia też stacje nadające 73/RR73. Auto wołanie woła je tak jak po CQ.',
    priority: 'Priorytet:',
    priority_tip: 'Kogo Auto wołanie woła najpierw. Najpierw nowy kraj: nowy kraj, potem nowy kwadrat, potem dalsza, potem silniejsza. Ostatnio zdekodowana: stacja zdekodowana jako ostatnia. Siła sygnału: najsilniejsza. Odległość: najdalsza.',
    new_country_first: 'Najpierw nowy kraj', last_decoded: 'Ostatnio zdekodowana',
    strongest: 'Siła sygnału', farthest: 'Odległość',
    mode_switch_label: 'MS %1/%2',
    ignore_list: 'Lista ignorowanych', permanent_ignore: 'Stała lista ignorowanych:',
    permanent_ignore_tip: 'Te znaki trafiają na listę ignorowanych przy starcie, po „Wyczyść listę” i od razu po dodaniu tutaj.',
    reset_interval: 'Czyszczenie listy co, minut:',
    generate: 'Generuj std. wiad.', generate_tip: 'Wygeneruj standardowe wiadomości minimalnego QSO',
    next: 'Nast.', next_tip: 'Ustaw następną wiadomość Tx w kolejce', next_tx: 'Następna %1',
    send_next_tip: 'Nadaj tę wiadomość w następnym okresie Tx',
    now: 'Teraz', now_tip: 'Przejdź na tę wiadomość Tx TERAZ',
    free_text_tip: 'Wpisz dowolny tekst (najwyżej 13 znaków)\nalbo wybierz makro z listy.\nENTER dodaje bieżący tekst do listy makr.\nListę można zmieniać w Ustawieniach (F2).',
    tx1_double_tip: 'Dwuklik włącza lub wyłącza użycie Tx1 na początku QSO',
    tx4_double_tip: 'Dwuklik przełącza w Tx4 między RRR a RR73\nRR73 należy używać tylko wtedy, gdy powtórzenia raczej nie będą potrzebne',
    tx5_double_tip: 'Dwuklik przywraca standardową wiadomość 73',
    tx5_right_tip: 'Prawy przycisk zachowuje dowolny tekst Tx5',
    tx_macros: 'Makra Tx', tx_macros_tip: 'Gotowe teksty dowolne', new_macro: 'Nowe makro',
    tx5_macros: 'Makra Tx5',
    add: 'Dodaj', delete: 'Usuń',
    country_filter: 'Filtr krajów:', decodes_hidden: 'Ukryte dekodowania:',
    qsos_sent: 'Wysłane QSO:', reset_counters: 'Zeruj liczniki', lookup: 'Szukaj', qrz_lookup: 'Szukaj na QRZ.com',
    open_hint: 'Folder z plikami „Zapisz wszystko” z WSJT-X albo jeden plik .wav na komputerze, na którym działa program.',
    realtime: 'W tempie odbioru, razem z wodospadem',
    cancel: 'Anuluj', play: 'Odtwórz', ok: 'OK',
    log_confirm: 'Kliknij OK, aby potwierdzić QSO:',
    log_call: 'Znak', log_start: 'Start', log_end: 'Koniec',
    log_time_tip: 'UTC: dzień/miesiąc/rok godziny:minuty:sekundy',
    log_freq_tip: 'Częstotliwość nadawania, MHz',
    rpt_sent: 'Rpt wysłany', rpt_rcvd: 'Rpt odebrany', log_grid: 'Lokator', log_name: 'Imię',
    tx_power: 'Moc Tx', retain: 'Zachowaj', comments: 'Uwagi', log_pick: 'QSO',
    log_no_call: 'Uwaga: pole Znak DX jest puste.',
    log_bad_time: '%1: dzień/miesiąc/rok godziny:minuty:sekundy, UTC.',
    log_bad_freq: 'Pasmo: częstotliwość nadawania w MHz.',
    log_bad_grid: 'Lokator: cztery lub sześć znaków albo nic.',
    log_logged: '%1 jest już w logu: OK zapisze QSO jeszcze raz.',
    log_logged_waiting: '%1 jest już w logu i trafi na stronę, gdy tylko się ona połączy: OK zapisze QSO jeszcze raz.',
    log_complete: 'Wymiana jest kompletna: oba raporty przeszły.',
    log_no_report: 'Wymiana nie jest kompletna: ich raport nie dotarł.',
    log_not_sent: 'Wymiana nie jest kompletna: nasz raport nie został wysłany.',
    log_not_acked: 'Wymiana nie jest kompletna: nie potwierdzili naszego raportu.',
    log_not_rogered: 'Wymiana nie jest kompletna: nie potwierdziliśmy ich raportu.',
    general: 'Ogólne', station_details: 'Dane stacji', my_call: 'Mój znak:', my_grid: 'Mój lokator:',
    display: 'Wyświetlanie', blank_line: 'Pusty wiersz między okresami dekodowania',
    blank_line_tip: 'Wstaw linię rozdzielającą okresy w Aktywności na paśmie.',
    blank_line_time: 'Pusty wiersz ze znacznikiem czasu',
    blank_line_time_tip: 'Pokaż linię rozdzielającą z czasem okresu dekodowania.',
    principal_prefix: 'Pokaż główny prefiks zamiast nazwy kraju',
    behavior: 'Zachowanie', rr73: 'RR73 zamiast RRR',
    tx_qsy_allowed: 'Pozwól zmieniać częstotliwość Tx podczas nadawania',
    tx_qsy_allowed_tip: 'Niektóre radia nie przyjmują poleceń CAT podczas nadawania. Przy pracy w splicie może być wtedy konieczne wyłączenie tej opcji.',
    quick_call: 'Dwuklik na znaku włącza Tx', quick_call_tip: 'Tryb automatycznego nadawania.',
    clock_group: 'Zegar',
    clock_sync: 'Bierz czas z serwerów czasu (SNTP)',
    clock_sync_tip: 'FT8 i FT4 wymagają zegara zgodnego z UTC co do sekundy. Program pyta serwery co 15 minut i prowadzi według nich własny czas: okresów, nadawania i logu. Zegar komputera zostaje bez zmian, więc uprawnienia administratora nie są potrzebne.',
    time_servers: 'Serwery czasu:',
    time_servers_tip: 'Nazwy serwerów NTP, z :port, jeśli nie jest to 123; kilka rozdziela się spacjami. Brany jest ten, który odpowie najszybciej.',
    clock_label: 'Zegar %1 s', clock_tip: 'UTC według %1: %2 s względem zegara komputera',
    clock_asking: 'Zegar: pytam', clock_no_server: 'Zegar: brak serwera',
    tx_watchdog: 'Strażnik Tx, minuty:', watchdog_off: '0 wyłącza',
    watchdog_label: 'WD:%1m', runaway: 'Zadziałał strażnik Tx',
    tune_watchdog: 'Strażnik strojenia, sekundy:',
    audio: 'Audio', soundcard: 'Karta dźwiękowa', input: 'Wejście:', output: 'Wyjście:', channel: 'Kanał:',
    mono: 'Mono', left: 'Lewy', right: 'Prawy', tx_level: 'Poziom Tx, dB:',
    system_default: 'Domyślne systemu',
    save_directory: 'Katalog zapisu', location: 'Miejsce:',
    radio: 'Radio', rig: 'Radio:', rig_none: 'Brak', cat_control: 'Sterowanie CAT',
    host: 'Host:', port: 'Port:', rig_mode_none: 'Bez zmian',
    split_operation: 'Praca w splicie', split_none: 'Brak', split_none_tip: 'Bez splitu (niezalecane).',
    split_rig: 'Radio', split_rig_tip: 'Użyj VFO A+B do splitu (działa z wieloma radiami, ale zajmuje oba VFO).',
    split_fake_it: 'Pozorny',
    split_fake_it_tip: 'Użyj tylko VFO A do splitu (program na czas nadawania zmienia częstotliwość radia).',
    rig_data: 'Dane radia', pwr_and_swr: 'Odczytuj i pokazuj PWR i SWR',
    pwr_and_swr_tip: 'Odczytuje i pokazuje moc i SWR radia podczas nadawania. Także ALC, jeśli radio je podaje; czego nie podaje, tego nie widać.',
    halt_swr: 'Zatrzymaj Tx, gdy SWR > 2,5', halt_swr_tip: 'Natychmiast przerywa nadawanie, gdy SWR przekroczy 2,5.',
    poll_interval: 'Okres odpytywania:', poll_suffix: 's',
    poll_interval_tip: 'Co ile odpytywać radio o stan. Przy dłuższym okresie zmiany w radiu są wykrywane później.',
    serial_port: 'Port szeregowy:', serial_port_tip: 'Port szeregowy używany do sterowania CAT.',
    network_server: 'Serwer sieciowy:',
    network_server_tip: 'Opcjonalna nazwa hosta i port usługi sieciowej.\nPuste pole oznacza rozsądną wartość dla tego komputera.\nFormaty:\n\thost:port\n\tadres-IPv4:port\n\t[adres-IPv6]:port',
    usb_device: 'Urządzenie USB:',
    usb_device_tip: 'Opcjonalna identyfikacja urządzenia.\nPuste pole oznacza rozsądną wartość dla radia.\nFormat:\n\t[VID[:PID[:VENDOR[:PRODUCT]]]]',
    serial_port_parameters: 'Parametry portu szeregowego', baud_rate: 'Prędkość (bod):',
    baud_rate_tip: 'Prędkość portu szeregowego; musi zgadzać się z ustawieniem radia.',
    data_bits: 'Bity danych', data_bits_tip: 'Liczba bitów danych interfejsu CAT radia (zwykle osiem).',
    default_value: 'Domyślne', seven: 'Siedem', eight: 'Osiem',
    stop_bits: 'Bity stopu', stop_bits_tip: 'Liczba bitów stopu interfejsu CAT radia (zob. instrukcję radia).',
    one: 'Jeden', two: 'Dwa',
    handshake: 'Kontrola przepływu', handshake_tip: 'Kontrola przepływu między tym komputerem a interfejsem CAT radia (zwykle "Brak", ale niektóre wymagają "Sprzętowa").',
    handshake_none: 'Brak', hardware: 'Sprzętowa',
    force_control_lines: 'Wymuś linie sterujące', force_control_lines_tip: 'Specjalne sterowanie liniami portu CAT.',
    high: 'Wysoki', low: 'Niski',
    test_cat: 'Test CAT',
    test_cat_tip: 'Próbuje połączyć się z radiem przy tych ustawieniach. Przycisk zrobi się zielony, gdy się uda, a czerwony, gdy jest problem.',
    test_ptt: 'Test PTT',
    test_ptt_tip: 'Próbuje włączyć nadajnik.\nKliknij ponownie, aby wyłączyć. Zwykle nie powinno być\nmocy na wyjściu, bo nie jest wytwarzany dźwięk.\nSprawdź, czy wskaźniki Tx radia i interfejsu\nzachowują się prawidłowo.',
    ptt_method: 'Metoda PTT',
    vox_tip: 'Bez PTT: nadajnik włącza VOX radia. Dla stacji bez interfejsu do radia.',
    dtr_tip: 'Steruje PTT radia linią DTR RS-232; potrzebny jest układ dopasowujący linię. Tak działają też niektóre fabryczne interfejsy. Można użyć linii DTR portu szeregowego CAT albo innego portu szeregowego.',
    cat_tip: 'Niektóre radia obsługują PTT poleceniem CAT;\nwybierz to, jeśli twoje to potrafi, a nie masz\ninnego interfejsu PTT.',
    rts_tip: 'Steruje PTT radia linią RTS RS-232; potrzebny jest układ dopasowujący linię. Tak działają też niektóre fabryczne interfejsy. Można użyć linii RTS portu szeregowego CAT albo innego portu szeregowego. Niedostępne na porcie CAT, gdy używa on sprzętowej kontroli przepływu.',
    ptt_port_tip: 'Port szeregowy RS-232 do sterowania PTT; dostępny, gdy wyżej wybrano DTR lub RTS. Może to być ten sam port co dla CAT.',
    the_cat_port: 'port CAT',
    audio_source: 'Źródło audio nadawania',
    audio_source_tip: 'Niektóre radia wybierają wejście audio poleceniem CAT;\nto ustawienie określa, które wejście będzie użyte\n(jeśli jest dostępne, zwykle najlepsze jest Rear/Data).',
    hamlib_library: 'Biblioteka Hamlib:',
    hamlib_library_tip: 'Gdzie jest biblioteka Hamlib. Puste: ta zainstalowana przez Aktualizuj Hamlib, a jeśli jej nie ma, systemowa; nadaje się też ta z WSJT-X (w Windows libhamlib-4.dll w jego folderze bin).',
    hamlib_missing: 'Brak biblioteki Hamlib (%1): tylko Hamlib NET rigctl i VOX.',
    hamlib_missing_omnirig: 'Brak biblioteki Hamlib (%1): tylko Hamlib NET rigctl, OmniRig i VOX.',
    in_use: 'W użyciu:',
    update_hamlib: 'Aktualizuj Hamlib',
    update_hamlib_tip: 'Pobiera Hamlib %1, wersję wypróbowaną z tym programem, z wydań Hamlib i sprawdza ją według SHA256. Będzie używana od następnego uruchomienia programu, dopóki pole Biblioteka Hamlib jest puste; obecna biblioteka zostaje na miejscu.',
    revert_update: 'Cofnij aktualizację',
    revert_update_tip: 'Od następnego uruchomienia programu wróć do biblioteki, którą zastąpiła aktualizacja.',
    backed_up: 'Kopia zapasowa:',
    backed_up_none: 'brak',
    downloading: 'Pobieranie…',
    after_restart: 'W użyciu od następnego uruchomienia programu.',
    colors: 'Kolory', decode_highlighting: 'Wyróżnianie dekodowań',
    kind_cq: 'CQ w wiadomości', kind_my_call: 'Mój znak w wiadomości', kind_tx: 'Nadana wiadomość',
    kind_dxcc: 'Nowe DXCC', kind_dxcc_band: 'Nowe DXCC na paśmie',
    kind_grid: 'Nowy lokator', kind_grid_band: 'Nowy lokator na paśmie',
    kind_call: 'Nowy znak', kind_call_band: 'Nowy znak na paśmie',
    kind_continent: 'Nowy kontynent', kind_continent_band: 'Nowy kontynent na paśmie',
    kind_cq_zone: 'Nowa strefa CQ', kind_cq_zone_band: 'Nowa strefa CQ na paśmie',
    kind_itu_zone: 'Nowa strefa ITU', kind_itu_zone_band: 'Nowa strefa ITU na paśmie',
    fg_unset: 'bez koloru tekstu', bg_unset: 'bez koloru tła',
    highlighting_tip: 'Włączaj i wyłączaj polami wyboru; prawy przycisk na pozycji zmienia lub usuwa kolor tekstu albo tła lub przywraca wartości domyślne. Przeciąganie zmienia priorytet: im wyżej, tym ważniejsza pozycja.\n\nKolor tekstu i tła mogą być ustawione lub nie; nieustawiony oznacza, że ten rodzaj go nie nadaje i mogą działać pozycje o niższym priorytecie.',
    foreground_color: 'Kolor tekstu ...', unset_foreground: 'Usuń kolor tekstu',
    background_color: 'Kolor tła ...', unset_background: 'Usuń kolor tła',
    reset_item: 'Przywróć domyślne dla tej pozycji',
    reset_1: 'Przywróć wyróżnianie: domyślne 1', reset_2: 'Przywróć wyróżnianie: domyślne 2',
    reset_tip: 'Przywraca wszystkim pozycjom powyżej domyślne wartości i priorytety.',
    rescan_log: 'Wczytaj ponownie log ADIF', rescan_log_tip: 'Czyta log ADIF od nowa, aby wiedzieć, co już zrobiono',
    by_mode: 'Wyróżniaj według trybu', by_mode_tip: 'Pokazuj nowe podmioty DXCC, lokatory i znaki osobno dla każdego trybu.',
    only_fields: 'Tylko pola lokatora', only_fields_tip: 'Wyróżniaj lokatory tylko z pól, z którymi nie było łączności',
    wae: 'Uwzględnij dodatkowe podmioty WAE', also_73: 'Wyróżniaj też wiadomości z 73 lub RR73',
    highlight_orange: 'Wyróżnij na pomarańczowo:', highlight_blue: 'Wyróżnij na niebiesko:',
    highlight_orange_tip: 'Wyróżnia znaki lub lokatory pomarańczowym tłem. Rozdziela się je przecinkami, a po każdym znaku musi być przecinek.\nPrefiks z dwóch lub trzech znaków kończy się średnikiem (SP;), a adresat CQ stoi między przecinkami (,EU,).',
    highlight_blue_tip: 'Wyróżnia znaki lub lokatory niebieskim tłem. Rozdziela się je przecinkami, a po każdym znaku musi być przecinek.\nPrefiks z dwóch lub trzech znaków kończy się średnikiem (SP;), a adresat CQ stoi między przecinkami (,EU,).',
    advanced: 'Zaawansowane', decoding: 'Dekodowanie', depth: 'Faza szybka:', preset: 'W tle:',
    fast: 'Szybko', normal: 'Normalnie', deep: 'Głęboko',
    economy: 'Oszczędnie', recommended: 'Zalecane', maximum: 'Maksimum',
    band_from: 'Od, Hz:', band_to: 'Do, Hz:',
    reporting: 'Raportowanie', network_services: 'Usługi sieciowe',
    psk: 'Włącz raporty do PSK Reporter', antenna: 'Antena:',
    udp_group: 'Serwer UDP', udp_server: 'Serwer UDP:', udp_port: 'Numer portu serwera UDP:',
    accept_udp: 'Przyjmuj żądania UDP',
    secondary_udp: 'Drugi serwer UDP', adif_broadcast_enabled: 'Rozsyłaj zapisane łączności w ADIF',
    server_name: 'Nazwa lub adres IP serwera:', server_port: 'Numer portu serwera:',
    web_group: 'Interfejs WWW', web_lan: 'Udostępnij tę stronę w sieci lokalnej',
    web_lan_hint: 'Wiersz stanu pokazuje wtedy adres dla innych urządzeń. Kto otworzy stronę, ten steruje stacją, także nadawaniem.',
    web_lan_tip: 'Wyłączone: strona jest dostępna tylko na tym komputerze. Włączone: także dla komputerów sieci lokalnej, pod adresem tego komputera i tym samym portem. Uruchomiony z --listen program używa podanego tam adresu, a to niczego nie zmienia. Wersja okienkowa udostępnia stronę tylko wtedy, gdy to jest włączone.',
    web_names: 'Nazwy w sieci:',
    web_names_tip: 'Nazwy, pod którymi strona otwiera się oprócz adresu tego komputera, np. nadana przez proxy w sieci (ft.lan); kilka rozdziela się spacjami. Pod nazwą, której tu nie ma, strona się nie otworzy, aby witryna z internetu nie dotarła do stacji pod własną nazwą.',
    filter_tab: 'Filtr krajów', country_filter_group: 'Filtr krajów',
    filter_exclude: 'Wyklucz: ukrywaj wykluczone kraje i nigdy z nimi nie pracuj',
    filter_hunt: 'Poszukiwane: pokazuj tylko poszukiwane kraje',
    filter_continents: 'Tylko kontynenty:',
    continents: ['Afryka', 'Antarktyda', 'Azja', 'Europa', 'Ameryka Pn.', 'Oceania', 'Ameryka Pd.'],
    filter_explained: 'Decyduje podmiot DXCC, a nie zgodność tekstu. Kraj jest najwyżej na jednej liście. Wykluczony kraj jest ukryty w Aktywności na paśmie i w Częstotliwości Rx, nie jest przekazywany innym programom przez UDP i nie pracuje się z nim: automat nie odpowie mu, cokolwiek nada, nie trafi on do Znaku DX i nie zostanie do niego wysłana żadna wiadomość. Jego stacje są wykluczone, skądkolwiek pracują, według znaku macierzystego: po wykluczeniu Stanów Zjednoczonych także DL/K1ABC w Niemczech i K1ABC/MM na morzu. Poszukiwane pokazują tylko poszukiwane kraje i mają pierwszeństwo: po ich wyłączeniu wykluczenia ukrywają to, co wcześniej. Poszukiwane i kontynenty tylko ukrywają, według miejsca pracy stacji: automat niczego nie zaczyna z ukrytą tak stacją, trwające QSO toczy się dalej, a taką stację nadal można zawołać ręcznie. Ukrywają też dekodowania, których kraju nie da się ustalić: dowolny tekst lub nierozwiązany znak <...>.',
    find_country: 'Pisz, aby znaleźć kraj…',
    show_all: 'Wszystkie', show_excluded: 'Wykluczone: %1', show_wanted: 'Poszukiwane: %1',
    untick_shown: 'Odznacz pokazane',
    col_exclude: 'Wyklucz', col_hunt: 'Poszukiwany', col_country: 'Kraj',
    exclude_country: 'Wyklucz: %1', hunt_country: 'Poszukiwany: %1',
    not_in_cty: '%1 — nie ma w cty.dat',
    no_cty: 'Nie ma cty.dat, więc nie ma krajów do zaznaczenia, a filtr nie potrafi ich rozróżnić.',
    hunt_empty: 'Poszukiwane nic nie robią, dopóki nie zaznaczysz kraju.',
    quick_exclude: 'Wyklucz (%1)',
    quick_exclude_tip: 'Ukrywaj wykluczone kraje i nigdy z nimi nie pracuj. Listy są w Ustawienia, Filtr krajów.',
    quick_hunt: 'Poszukiwane (%1)',
    quick_hunt_tip: 'Pokazuj tylko poszukiwane kraje. Po wyłączeniu wykluczenia zostają bez zmian.',
    quick_continents: 'Kontynenty:',
    quick_continents_tip: 'Pokazuj tylko wciśnięte kontynenty; gdy żaden nie jest wciśnięty, wszystkie.',
    site_tab: 'Strona dyplomów', callbook_tab: 'Callbook', automation_tab: 'Automatyka', site_enabled: 'Wysyłaj zapisane QSO na uahamaward.com',
    websocket_port: 'Port WebSocket:',
    language_tab: 'Język', language: 'Język interfejsu:',
    off: 'wył.',
    qrz_user: 'Użytkownik QRZ.com:', password: 'Hasło:',
    config_dir: 'Ustawienia, log i cty.dat są w %1',
    receiving: 'Odbiór', playback: 'Odtwarzanie nagrań', monitor_off: 'Bez odbioru',
    tx_status: 'Tx: %1', last_tx: 'Ostatnie Tx: %1', simulated: '(nagranie: nic nie jest nadawane)',
    rig_none_status: 'Radio: brak', rig_connected: 'Radio: %1 MHz', rig_off: 'Radio: brak połączenia',
    clipping: 'przesterowanie %1 %',
    filter_status: 'Filtr: %1 (ukryto %2)',
    status_hunting: 'poszukiwane %1', status_excluding: 'wykluczone %1',
    site_connected: 'UaHam: połączono, wysłano %1', site_waiting: 'UaHam: czeka na %1', site_unsent: ', niewysłane: %1',
    connected_on_port: 'połączono na porcie %1', waiting_on_port: 'czeka na przeglądarkę na porcie %1',
    site_error: 'błąd: %1',
    add_qrz: 'Dodaj konto QRZ.com w Ustawienia → Callbook, aby zobaczyć, kto to jest.',
    open_qrz: 'Otwórz na qrz.com', qrz_failed: 'QRZ.com: %1',
    logged: 'QSO z %1 zapisane', logged_simulated: 'QSO z %1 kompletne (nagranie: nie zapisano)',
    playback_done: 'Nagrania odtworzone',
    new_entity: 'nowy kraj', new_square: 'nowy kwadrat', worked_before: 'już zrobiony',
    cq_elsewhere: 'CQ do innych', background_wave: 'znalezione po upływie czasu na odpowiedź',
    low_confidence: 'znalezione przy założeniu, że część jest znana, i słabo pasuje do sygnału',
    doubt_square: 'kwadrat nie leży w kraju tego znaku: najpewniej nikt tego nie nadał',
    doubt_no_country: 'żaden kraj nie ma takiego znaku: najpewniej nikt tego nie nadał',
    doubt_hash_square: 'kwadrat od znaku słyszanego tylko jako hash: najpewniej nikt tego nie nadał',
    doubt_rover: 'rover, /R, pracuje w zawodach UKF, a nie na tym paśmie: najpewniej nikt tego nie nadał',
    doubt_free_text: 'dowolny tekst z trzynastu znaków bez spacji: najpewniej nikt tego nie nadał',
    doubt_telemetry: 'telemetria, której prawie nigdy się nie nadaje: najpewniej nikt tego nie nadał',
    doubt_contest: 'wymiana z zawodów od znaku niesłyszanego inaczej: poza zawodami najpewniej nikt tego nie nadał',
    doubt_hash_fox: 'wiadomość DXpedycji od Foxa słyszanego tylko jako hash: najpewniej nikt tego nie nadał',
    set_call: 'Podaj Mój znak i Mój lokator w Ustawieniach.',
  },
  nl: {
    offline: 'Geen verbinding met het programma. Nieuwe poging…',
    mode: 'Mode', band: 'Band', mhz: 'MHz', hz: 'Hz',
    open_recordings: 'Opnamen openen…', settings: 'Instellingen',
    select: 'Kiezen', select_tip: 'Kies uit de mappen van de computer waarop het programma draait.',
    up: 'Omhoog', up_tip: 'De map waarin deze staat', places: 'Plaatsen', look_in: 'Zoeken in:',
    file: 'Bestand', view_menu: 'Beeld', decode_menu: 'Decoderen', settings_menu: 'Instellingen…',
    delete_saved: 'Alle opgeslagen *.wav- en *.c2-bestanden verwijderen', confirm_delete: 'Verwijderen bevestigen',
    delete_saved_ask: 'Weet u zeker dat u alle *.wav- en *.c2-bestanden in "%1" wilt verwijderen?',
    delete_saved_note: 'Alleen opnamen die "Opslaan" heeft gemaakt worden verwijderd: andere bestanden blijven.',
    yes: 'Ja', no: 'Nee',
    enable_ap: 'AP inschakelen',
    wide_graph: 'Wide Graph', wide_graph_tip: 'Toont de waterval',
    dark_style: 'Donkere weergave',
    agcc: 'AGCc',
    agcc_tip: 'AGC-compensatie: vlakt de versterking van de ontvanger aan het begin van elke periode af. Voor een ontvanger met ingeschakelde AGC.',
    save_menu: 'Opslaan', save_none: 'Geen', save_decoded: 'Gedecodeerde opslaan', save_all: 'Alles opslaan',
    remove_after_30_days: 'Opgeslagen bestanden na 30 dagen verwijderen',
    all_txt_one: 'ALL.TXT niet splitsen', all_txt_yearly: 'ALL.TXT per jaar splitsen',
    all_txt_monthly: 'ALL.TXT per maand splitsen', all_txt_off: 'ALL.TXT niet schrijven',
    help_menu: 'Help', about: 'Over FT Station', author_role: 'Software-engineer',
    disclaimer: 'FT Station wordt zonder enige garantie geleverd. Gebruik is op eigen risico: de auteur is niet aansprakelijk voor schade door het gebruik ervan.',
    band_activity: 'Bandactiviteit', rx_frequency: 'Rx-frequentie', number: '#', message: 'Bericht',
    controls: 'Regelaars', start: 'Start', start_tip: 'Frequentie aan de linkerrand van de waterval',
    bins_per_pixel: 'Bins/pixel', bins_per_pixel_tip: 'Compressiefactor van de frequentieschaal',
    n_avg: 'N gem.', n_avg_tip: "Aantal gemiddelde FFT's (bepaalt de snelheid van de waterval)",
    palette: 'Palet', palette_tip: 'Kies het palet van de waterval',
    flatten: 'Afvlakken', flatten_tip: 'Vlakt de basislijn van het spectrum af over de gedecodeerde band.',
    gain: 'Versterking', gain_tip: 'Versterking van de waterval', zero: 'Nulpunt', zero_tip: 'Nulpunt van de waterval',
    time_stamp: 'Tijdstempel', time_stamp_tip: 'Plaats van het tijdstempel boven elke intervallijn',
    stamp_off: 'Uit', stamp_left: 'Links', stamp_right: 'Rechts', wf_bars: 'Balken', wf_freq: 'Freq',
    spec_current: 'Huidig', spec_cumulative: 'Cumulatief', spec_linear_avg: 'Lin. gem.', spec_tip: 'Kies de gegevens voor het spectrum',
    smooth: 'Gladder', smooth_tip: 'Gladmaken van het lineair gemiddelde spectrum',
    spec_percent: 'Spec', spec_percent_tip: 'Stelt in welk deel van het venster het spectrum inneemt.',
    spec_gain: 'Versterking van het spectrum', spec_zero: 'Nulpunt van het spectrum',
    log_qso: 'QSO loggen',
    log_qso_tip: 'Schrijft een QSO in het log: het venster toont wat erin komt, en OK schrijft het.',
    monitor: 'Monitor', erase: 'Wissen', enable_tx: 'Tx inschakelen', halt_tx: 'Tx stoppen',
    stop: 'Stop', stop_tip: 'Stop met ontvangen of met afspelen van de opnamen.',
    tune: 'Afstemmen', tune_tip: 'Zuivere Tx-toon aan/uit', seconds_left: '%1 s',
    pwr: 'Pwr', pwr_tip: 'Digitale zendversterking %1 dB',
    erase_tip: 'Wist het rechtervenster. Dubbelklik wist beide vensters.',
    decode: 'Decoderen', decode_tip: 'Laatste Rx-periode op de QSO-frequentie decoderen',
    auto_cq: 'Auto CQ', auto_call: 'Auto roepen', auto_queue: 'Auto wachtrij',
    dx_call: 'DX-call', dx_grid: 'DX-locator', reports: 'Rapporten', sent_rcvd: 'verz. %1, ontv. %2',
    bearing: 'Az: %1   %2 km',
    lookup_tip: 'Zoek de roepletters in de database.\nRechtsklik zoekt de roepletters op QRZ.com.',
    add_tip: 'Voeg roepletters en locator toe aan de database.\nRechtsklik zoekt de roepletters op hamqth.com.',
    add_to_call3: 'Toevoegen aan CALL3.TXT', call3_replace: '%1\nstaat al in CALL3.TXT, vervangen?',
    dx_call_tip: 'Roepletters van het te werken station', dx_grid_tip: 'Locator van het te werken station',
    report: 'Rapport', db: 'dB',
    report_tip: 'Signaalrapport: signaal-ruisverhouding in 2500 Hz referentiebandbreedte (dB).',
    meter_power: 'PWR', meter_power_tip: 'Uitgangsvermogen volgens de set, ten opzichte van het volle vermogen.',
    meter_swr: 'SWR', meter_swr_tip: 'SWR volgens de set: geel boven 1,5, rood boven 2.',
    meter_alc: 'ALC',
    meter_alc_tip: 'ALC volgens de set; bij FT8 kan die het best niet aanspreken. De schaal is die van de set: meestal 0 tot 1, bij de TS-480 0 tot 5.',
    callers: 'Aanroepers', next_caller: 'Volgende aanroeper', next_caller_tip: 'Antwoord het eerste station dat in de wachtrij staat',
    caller_tip: 'Dubbelklik: antwoord dit station',
    caller_calling: 'roept', caller_working: 'in QSO', caller_postponed: 'uitgesteld',
    caller_back: 'terug', caller_back_roger: 'terug, wacht op RR73', caller_logged: 'gelogd', caller_gone: 'weg', caller_gone_tried: 'weg, geen antwoord',
    pounce: 'Op de loer',
    cq_only: 'Alleen CQ', cq_only_tip: 'Alleen CQ-berichten.',
    cq_73: 'CQ/73', cq_73_tip: 'Alleen CQ- of 73-berichten.',
    pounce_tip: 'Met deze optie en roepletters in het veld DX-call wordt het station geroepen zodra het met CQ of 73 te horen is. Tx inschakelen moet aan staan: tot dan gaat er niets uit.',
    hold_tx: 'Tx-freq vasthouden', tx_first: 'Tx even/1e',
    hound_button_tip: 'FT8-Hound-modus aan/uit.',
    rx_all_freqs: 'Rx alle freq', rx_all_freqs_tip: 'Decodeer ook andere Hounds die boven 1000 Hz audio roepen',
    hound: 'Hound', hound_tip: 'FT8-DXpeditiemodus: Hound-operator die het DX-station roept.',
    hound_watchdog_label: 'HWD:%1m', special_activity: 'Speciale activiteit',
    call_info: 'Callinfo',
    heard_by_tab: 'Gehoord door', heard_by_ask: 'PSK Reporter vragen',
    heard_by_ask_tip: 'Vraagt elke vijf minuten terwijl u zendt, en tot tien minuten daarna, aan pskreporter.info wie uw roepletters heeft gehoord. Alleen uw roepletters worden verstuurd. Stations die u op de band antwoorden, verschijnen hier ook zonder dit.',
    heard_by_setting: 'PSK Reporter vragen wie mij hoort (tabblad "Gehoord door")', heard_by_asked: 'gevraagd om %1 UTC',
    heard_by_none: 'Niemand in het laatste half uur. Hier verschijnen stations die u op de band antwoorden en, met het vakje aangevinkt, de meldingen van PSK Reporter over u.',
    heard_by_summary: 'Stations: %1, landen: %2 in de laatste 30 minuten', heard_by_farthest: '; de verste %1, %2 km',
    heard_balance: 'Men hoort u op %1 dB ten opzichte van hoe u hen hoort (mediaan; stations: %2)',
    heard_weak: 'Men hoort u %1 dB slechter dan u hen hoort (mediaan; stations: %2). Als uw vermogen vergelijkbaar is, controleer dan het audioniveau en de ALC, de antenne en de SWR.',
    heard_by_columns: 'UTC|Call|Land|Locator|km|dB|Band|Tx Hz|Via', heard_by_air: 'op de band',
    ignore_tab: 'Negeren', ignored_stations: 'Genegeerde stations',
    ignored_tip: 'Roepletters op deze lijst, door Auto negeren of met de hand geplaatst, verschijnen niet in Bandactiviteit tenzij ze u roepen, en de automaat antwoordt of roept ze niet. Eén call per regel.',
    auto_ignore: 'Auto negeren',
    auto_ignore_tip: 'Als de Tx-watchdog afloopt terwijl Auto roepen een station roept, komt het op de negeerlijst.',
    add_station: 'Station toevoegen', add_station_tip: 'Voeg de huidige DX-call toe aan de lijst met genegeerde stations.',
    add_to_perm_ignore: 'Altijd negeren',
    add_to_perm_ignore_tip: 'Voeg de huidige negeerlijst toe aan de permanente in de instellingen (vult alleen aan, verwijdert nooit).',
    clear: 'Leegmaken', clear_ignore_tip: 'Maak de lijst met genegeerde stations leeg: alleen de permanente blijft erop staan.',
    ignore_station: 'Station negeren', ignore_station_tip: 'Zet het station op de tijdelijke negeerlijst.',
    others_tab: 'Overige', mode_switching: 'Modewisseling', smart_mode_switching: 'Slimme modewisseling',
    mode_switching_smart_tip: "Auto roepen gedurende zoveel perioden met niemand om te roepen, dan Auto CQ gedurende zoveel onbeantwoorde CQ's, en weer opnieuw.\n\nLinksklik zet de modewisseling aan/uit.\nRechtsklik zet de slimme modewisseling aan.\nDie heft Tx-freq vasthouden op tijdens Auto roepen en zoekt een vrije frequentie voor de eerste Auto CQ.",
    mode_now: 'Nu wisselen', mode_now_tip: 'Direct van Auto CQ naar Auto roepen wisselen.',
    free_freq_auto: 'Auto', free_freq_tip: 'Stelt de Tx-frequentie automatisch in op grond van de activiteit op de band.',
    free_freq_after: 'Zoek vrije freq na auto band-/modewisseling', free_freq_wide: 'Breed (200-3000)', free_freq_narrow: 'Smal (500-2000)',
    free_freq_follow: 'Houd Tx op een rustige frequentie', free_freq_follow_tip: 'Met Tx ingeschakeld en geen lopend QSO gaat de Tx-frequentie naar de rustigste plek van uw halve minuut in de waterval zodra de eigen plek 10 dB luider is. Niet met "Tx-freq vasthouden". Ook "Auto" kijkt naar de waterval van die halve minuut.',
    free_freq_hint: 'Een klik kiest één keer, nu, en de statusbalk zegt wat en waarom. Rechtsklik zet "Houd Tx op een rustige frequentie" aan of uit: de knop is groen zolang het aan staat, en met Tx ingeschakeld en geen lopend QSO verhuist de Tx-frequentie dan vanzelf als haar plek 10 dB luider wordt dan de rustigste.',
    free_moved_waterfall: '%1: Tx van %2 naar %3 Hz, de rustigste plek in de waterval van uw halve minuut',
    free_stays_waterfall: '%1: Tx blijft op %2 Hz, nergens in de waterval van uw halve minuut is het duidelijk rustiger',
    free_moved_decodes: '%1: Tx van %2 naar %3 Hz, vrij van de decodes (uw halve minuut nog niet gehoord)',
    free_stays_decodes: '%1: Tx blijft op %2 Hz, geen decodes in de buurt (uw halve minuut nog niet gehoord)',
    free_none: '%1: geen vrije Tx-frequentie tussen %2 en %3 Hz',
    filtering: 'Filters',
    filtering_tip: 'Laat uit Bandactiviteit en Auto roepen de stations weg die de tabbladen Filters en Prefixen en het Min. signaal van het tabblad Overige uitfilteren. Een station dat ons roept en dat in QSO zijn altijd zichtbaar.',
    alerts_tab: 'Meldingen', enable_alerts: 'Geluidsmeldingen inschakelen',
    enable_alerts_tip: 'Zet geluidsmeldingen aan/uit. Ze klinken op het standaard audioapparaat, maar niet zolang de uitgang naar de set dat apparaat is.',
    audio_alerts: 'Geluidsmeldingen',
    alert_continent: 'Nieuw continent', alert_continent_band: 'Nieuw continent op band', alert_dxcc: 'Nieuwe DXCC', alert_dxcc_band: 'Nieuwe DXCC op band',
    alert_cq_zone: 'Nieuwe CQ-zone', alert_cq_zone_band: 'Nieuwe CQ-zone op band', alert_itu_zone: 'Nieuwe ITU-zone', alert_itu_zone_band: 'Nieuwe ITU-zone op band',
    alert_grid: 'Nieuwe locator', alert_grid_band: 'Nieuwe locator op band', alert_my_call: 'Mijn call',
    alert_wanted: 'Gezochte calls, locators, prefixen en gerichte oproepen', alert_dx_call: 'DX-call of DX-locator in bericht', alert_cq: 'CQ in bericht',
    alert_wanted_tip: 'Gezochte calls, locators, prefixen en gerichte oproepen. Deze soort gebruikt de items van "Oranje markeren" en "Blauw markeren".',
    test_alerts: 'Test', test_alerts_tip: 'Test de geluiden van de meldingen.',
    alert_note_1: 'Geluidsmeldingen klinken op het standaard audioapparaat (meestal de luidsprekers van de pc).',
    alert_note_2: 'De set mag NIET via het standaardapparaat zijn aangesloten: ft-station speelt ze niet af op het uitvoerapparaat van de set.',
    alert_note_3: 'Stel het tabblad Kleuren zinvol in, zodat u ziet welk bericht de melding gaf.',
    alert_note_4: '"Gezochte calls, locators, prefixen en gerichte oproepen" gebruikt de items van "Oranje markeren" en "Blauw markeren".',
    alert_note_page: 'Ook deze pagina speelt ze af, zolang ze op een andere computer open is dan die van het programma.',
    new_alerts_tip: 'Als een station dat CQ roept aan de keuze voldoet, klinkt een geluid en komen de gegevens in het meldingenlog.',
    custom_alerts: 'Eigen meldingen',
    custom_alerts_tip: "Hier legt u eigen criteria voor meldingen vast.\nTeksten gescheiden door komma's worden vergeleken met de stations die CQ roepen.\nDat kunnen prefixen, suffixen of hele calls zijn.\nVoorbeeld: SP,SQ,HF,SQ9FVE,FVE",
    alerts_log: 'Meldingenlog', alerts_log_tip: 'Hier staat de hele geschiedenis van de meldingen.',
    prefixes_tab: 'Prefixen', new_on_band: 'Nieuw op band', new_any: 'Nieuw',
    new_on_band_tip: 'In Bandactiviteit verschijnen alleen stations met op de band nieuwe Call/DXCC/Continent...',
    new_any_tip: 'In Bandactiviteit verschijnen alleen stations met nieuwe Call/DXCC/Continent...',
    news_call: 'Call', news_dxcc: 'DXCC', news_continent: 'Continent', news_grid: 'Locator', news_cq_zone: 'CQ-zone', news_itu_zone: 'ITU-zone',
    min_signal: 'Min. signaal', min_signal_tip: 'Toon alleen stations met een signaal sterker dan... Bij -30 staat het uit.',
    prefix_filter: 'Prefixfilter:',
    prefix_filter_tip: 'Regelt het prefixfilter\n- Uit: geen prefixfilter\n- Uitsluiten: prefixen op de lijst uitsluiten\n- Opnemen: alleen prefixen op de lijst',
    mode_off: 'Uit', mode_include: 'Opnemen', mode_exclude: 'Uitsluiten', mode_show_only: 'Alleen tonen', mode_prefer: 'Voorkeur',
    prefix_lines: 'Prefixen per band:',
    prefix_lines_tip: "Lijst van prefixen en DXCC's die in Bandactiviteit worden opgenomen of uitgesloten.\nPrefixen of Engelse DXCC-namen (met '+' ervoor) zijn mogelijk.\nElke regel bevat de items voor één band.\nVoorbeeld:\n80m:SP,GB,DE\n40m:+poland,+england,+germany",
    cq_dx_from: 'CQ DX negeren uit:', cq_dx_from_tip: 'Negeert stations uit uw eigen continent die CQ DX roepen.',
    cq_targets: 'CQ-doelen',
    cq_targets_tip: 'Hier kunt u bepaalde CQ-doelen opnemen of uitsluiten, bijv. CQ EU, CQ SP enz.\nBij "Alleen tonen" verschijnen alleen stations met een passend CQ-doel.\nBij "Voorkeur" gaan passende CQ-doelen voor op andere decodes.',
    cq_target_list_tip: "Lijst van CQ-doelen, gescheiden door komma's.\nVoorbeeld: NA,AS,JA,TEST,VK",
    filter_callers: 'Filters ook toepassen op stations die ons roepen',
    filter_callers_tip: 'Controleert bij CQ of het antwoordende station door ons filter komt.\nZo niet, dan antwoordt het programma niet automatisch.',
    auto_call_turn: 'Auto roepen #', auto_cq_turn: 'Auto CQ #',
    alternate: 'Auto CQ wisselt even/oneven',
    alternate_tip: 'Wissel bij ingeschakelde modewisseling Tx even/oneven aan het begin van elke Auto CQ-cyclus.',
    treat_73: '73 als CQ behandelen',
    treat_73_tip: 'Toon bij "Alleen CQ" ook stations die 73/RR73 zenden. Auto roepen roept ze zoals bij een CQ.',
    priority: 'Prioriteit:',
    priority_tip: 'Wie Auto roepen eerst roept. Nieuw land eerst: een nieuw land, dan een nieuw vak, dan het verste, dan het sterkste. Laatst gedecodeerd: het laatst gedecodeerde station. Signaalsterkte: het sterkste. Afstand: het verste.',
    new_country_first: 'Nieuw land eerst', last_decoded: 'Laatst gedecodeerd',
    strongest: 'Signaalsterkte', farthest: 'Afstand',
    mode_switch_label: 'MS %1/%2',
    ignore_list: 'Negeerlijst', permanent_ignore: 'Permanente negeerlijst:',
    permanent_ignore_tip: 'Deze roepletters komen op de negeerlijst bij het starten, bij ‘Leegmaken’ en direct bij toevoegen hier.',
    reset_interval: 'Lijst opnieuw instellen na, minuten:',
    generate: 'Std.-berichten maken', generate_tip: 'Maak de standaardberichten voor een minimaal QSO',
    next: 'Volg.', next_tip: 'Zet het volgende Tx-bericht klaar', next_tx: 'Volgende %1',
    send_next_tip: 'Zend dit bericht in het volgende Tx-interval',
    now: 'Nu', now_tip: 'Schakel NU over op dit Tx-bericht',
    free_text_tip: "Typ een vrije tekst (hoogstens 13 tekens)\nof kies een macro uit de lijst.\nENTER voegt de huidige tekst toe aan de\nmacro's. De lijst past u aan in Instellingen (F2).",
    tx1_double_tip: 'Dubbelklik om een QSO wel of niet met het Tx1-bericht te beginnen',
    tx4_double_tip: 'Dubbelklik om in Tx4 te wisselen tussen RRR en RR73\nGebruik RR73 alleen als herhalingen waarschijnlijk niet nodig zijn',
    tx5_double_tip: 'Dubbelklik om het standaard 73-bericht te herstellen',
    tx5_right_tip: 'Rechtsklik om de vrije tekst van Tx5 te behouden',
    tx_macros: "Tx-macro's", tx_macros_tip: 'Vooraf ingestelde vrije teksten', new_macro: 'Nieuwe macro',
    tx5_macros: "Tx5-macro's",
    add: 'Toevoegen', delete: 'Verwijderen',
    country_filter: 'Landenfilter:', decodes_hidden: 'Verborgen decodes:',
    qsos_sent: "QSO's verzonden:", reset_counters: 'Tellers op nul', lookup: 'Zoeken', qrz_lookup: 'Zoeken op QRZ.com',
    open_hint: 'Een map met ‘Alles opslaan’-bestanden van WSJT-X, of één .wav-bestand, op de computer waarop het programma draait.',
    realtime: 'In het tempo van de band, met waterval en al',
    cancel: 'Annuleren', play: 'Afspelen', ok: 'OK',
    log_confirm: 'Klik op OK om het volgende QSO te bevestigen:',
    log_call: 'Call', log_start: 'Start', log_end: 'Einde',
    log_time_tip: 'UTC: dag/maand/jaar uren:minuten:seconden',
    log_freq_tip: 'De zendfrequentie, MHz',
    rpt_sent: 'Rpt verzonden', rpt_rcvd: 'Rpt ontvangen', log_grid: 'Locator', log_name: 'Naam',
    tx_power: 'Zendvermogen', retain: 'Behouden', comments: 'Opmerkingen', log_pick: "QSO's",
    log_no_call: 'Let op: het veld DX-call is leeg.',
    log_bad_time: '%1: dag/maand/jaar uren:minuten:seconden, UTC.',
    log_bad_freq: 'Band: de zendfrequentie in MHz.',
    log_bad_grid: 'Locator: vier of zes tekens, of geen.',
    log_logged: '%1 staat al in het log: OK schrijft het QSO nog een keer.',
    log_logged_waiting: '%1 staat al in het log en gaat naar de site zodra de pagina daarvan verbonden is: OK schrijft het QSO nog een keer.',
    log_complete: 'De uitwisseling is compleet: beide rapporten zijn doorgekomen.',
    log_no_report: 'De uitwisseling is niet compleet: hun rapport is niet gekomen.',
    log_not_sent: 'De uitwisseling is niet compleet: ons rapport is niet verzonden.',
    log_not_acked: 'De uitwisseling is niet compleet: zij hebben ons rapport niet bevestigd.',
    log_not_rogered: 'De uitwisseling is niet compleet: wij hebben hun rapport niet bevestigd.',
    general: 'Algemeen', station_details: 'Stationsgegevens', my_call: 'Mijn call:', my_grid: 'Mijn locator:',
    display: 'Weergave', blank_line: 'Lege regel tussen decodeerperioden',
    blank_line_tip: 'Zet een scheidingslijn tussen de perioden in Bandactiviteit.',
    blank_line_time: 'Lege regel met tijdstempel',
    blank_line_time_tip: 'Toon de scheidingslijn tussen de perioden met de tijd van de periode.',
    principal_prefix: 'Toon hoofdprefix in plaats van landnaam',
    behavior: 'Gedrag', rr73: 'RR73 in plaats van RRR',
    tx_qsy_allowed: 'Wijzigen van Tx-frequentie tijdens zenden toestaan',
    tx_qsy_allowed_tip: 'Sommige sets verwerken geen CAT-opdrachten tijdens het zenden. Bij split moet u deze optie dan mogelijk uitzetten.',
    quick_call: 'Dubbelklik op call schakelt Tx in', quick_call_tip: 'Automatisch zenden.',
    clock_group: 'Klok',
    clock_sync: 'Tijd van tijdservers nemen (SNTP)',
    clock_sync_tip: 'FT8 en FT4 vragen een klok die hoogstens een seconde van UTC afwijkt. Het programma vraagt de servers elke 15 minuten en houdt daarmee zijn eigen tijd bij: voor de perioden, het zenden en het log. De klok van de computer blijft ongewijzigd, dus er zijn geen beheerdersrechten nodig.',
    time_servers: 'Tijdservers:',
    time_servers_tip: 'Namen van NTP-servers, met :poort als die niet 123 is; meerdere gescheiden door spaties. De snelste wordt genomen.',
    clock_label: 'Klok %1 s', clock_tip: 'UTC volgens %1: %2 s ten opzichte van de klok van de computer',
    clock_asking: 'Klok: vraagt', clock_no_server: 'Klok: geen server',
    tx_watchdog: 'Tx-watchdog, minuten:', watchdog_off: '0 is uit',
    watchdog_label: 'WD:%1m', runaway: 'Tx-watchdog afgelopen',
    tune_watchdog: 'Afstemwatchdog, seconden:',
    audio: 'Audio', soundcard: 'Geluidskaart', input: 'Ingang:', output: 'Uitgang:', channel: 'Kanaal:',
    mono: 'Mono', left: 'Links', right: 'Rechts', tx_level: 'Tx-niveau, dB:',
    system_default: 'Systeemstandaard',
    save_directory: 'Opslagmap', location: 'Plaats:',
    radio: 'Radio', rig: 'Set:', rig_none: 'Geen', cat_control: 'CAT-besturing',
    host: 'Host:', port: 'Poort:', rig_mode_none: 'Ongewijzigd laten',
    split_operation: 'Splitbedrijf', split_none: 'Geen', split_none_tip: 'Geen split gebruiken (niet aanbevolen).',
    split_rig: 'Set', split_rig_tip: "Gebruik VFO A+B voor split (werkt met veel sets, maar houdt beide VFO's bezet).",
    split_fake_it: 'Gesimuleerd',
    split_fake_it_tip: 'Gebruik alleen VFO A voor split (het programma wijzigt tijdens het zenden tijdelijk de frequentie van de set).',
    rig_data: 'Gegevens van de set', pwr_and_swr: 'PWR en SWR uitlezen en tonen',
    pwr_and_swr_tip: 'Leest bij het zenden vermogen en SWR van de set uit en toont ze. Ook ALC, als de set die geeft; wat hij niet geeft, wordt niet getoond.',
    halt_swr: 'Tx stoppen bij SWR > 2,5', halt_swr_tip: 'Stopt direct met zenden als de SWR boven 2,5 komt.',
    poll_interval: 'Opvraaginterval:', poll_suffix: 's',
    poll_interval_tip: 'Hoe vaak de status van de set wordt opgevraagd. Bij langere intervallen worden wijzigingen op de set later opgemerkt.',
    serial_port: 'Seriële poort:', serial_port_tip: 'Seriële poort voor de CAT-besturing.',
    network_server: 'Netwerkserver:',
    network_server_tip: 'Optionele hostnaam en poort van de netwerkdienst.\nLaat leeg voor een zinnige standaard op deze computer.\nFormaten:\n\thostnaam:poort\n\tIPv4-adres:poort\n\t[IPv6-adres]:poort',
    usb_device: 'USB-apparaat:',
    usb_device_tip: 'Optionele aanduiding van het apparaat.\nLaat leeg voor een zinnige standaard voor de set.\nFormaat:\n\t[VID[:PID[:VENDOR[:PRODUCT]]]]',
    serial_port_parameters: 'Parameters van de seriële poort', baud_rate: 'Baudrate:',
    baud_rate_tip: 'Snelheid van de seriële poort; moet overeenkomen met de instelling van de set.',
    data_bits: 'Databits', data_bits_tip: 'Aantal databits van de CAT-interface van de set (meestal acht).',
    default_value: 'Standaard', seven: 'Zeven', eight: 'Acht',
    stop_bits: 'Stopbits', stop_bits_tip: 'Aantal stopbits van de CAT-interface van de set (zie de handleiding van de set).',
    one: 'Eén', two: 'Twee',
    handshake: 'Handshake', handshake_tip: 'Datastroombesturing tussen deze computer en de CAT-interface van de set (meestal "Geen", maar sommige vragen "Hardware").',
    handshake_none: 'Geen', hardware: 'Hardware',
    force_control_lines: 'Stuurlijnen forceren', force_control_lines_tip: 'Speciale besturing van de stuurlijnen van de CAT-poort.',
    high: 'Hoog', low: 'Laag',
    test_cat: 'CAT testen',
    test_cat_tip: 'Probeert met deze instellingen verbinding te maken met de set. De knop wordt groen als het lukt en rood bij een probleem.',
    test_ptt: 'PTT testen',
    test_ptt_tip: 'Probeert de zender in te schakelen.\nKlik nogmaals om uit te schakelen. Normaal hoort er geen\nvermogen uit te komen, want er wordt geen audio gemaakt.\nControleer of de Tx-aanduidingen van set en\ninterface zich gedragen zoals verwacht.',
    ptt_method: 'PTT-methode',
    vox_tip: 'Geen PTT-schakeling: de VOX van de set schakelt de zender. Voor stations zonder interface voor de set.',
    dtr_tip: 'Schakelt de PTT van de set met de RS-232-stuurlijn DTR; daarvoor is een passende schakeling nodig. Ook sommige kant-en-klare interfaces werken zo. Mogelijk zijn de DTR-lijn van de CAT-poort of die van een andere seriële poort.',
    cat_tip: 'Sommige sets schakelen PTT via CAT-opdrachten;\nkies dit als de uwe dat kan en u\ngeen andere PTT-interface hebt.',
    rts_tip: 'Schakelt de PTT van de set met de RS-232-stuurlijn RTS; daarvoor is een passende schakeling nodig. Ook sommige kant-en-klare interfaces werken zo. Mogelijk zijn de RTS-lijn van de CAT-poort of die van een andere seriële poort. Niet beschikbaar op de CAT-poort als die hardwarematige datastroombesturing gebruikt.',
    ptt_port_tip: 'De seriële RS-232-poort voor de PTT; beschikbaar als hierboven DTR of RTS is gekozen. Het mag dezelfde zijn als die voor de CAT-besturing.',
    the_cat_port: 'de CAT-poort',
    audio_source: 'Audiobron bij zenden',
    audio_source_tip: 'Sommige sets kiezen de audio-ingang met een CAT-opdracht;\nhier stelt u in welke ingang wordt gebruikt\n(indien aanwezig is Rear/Data meestal het best).',
    hamlib_library: 'Hamlib-bibliotheek:',
    hamlib_library_tip: 'Waar de Hamlib-bibliotheek staat. Leeg: die van Hamlib bijwerken, en anders die van het systeem; die van WSJT-X kan ook (libhamlib-4.dll in de map bin onder Windows).',
    hamlib_missing: 'Geen Hamlib-bibliotheek (%1): alleen Hamlib NET rigctl en VOX.',
    hamlib_missing_omnirig: 'Geen Hamlib-bibliotheek (%1): alleen Hamlib NET rigctl, OmniRig en VOX.',
    in_use: 'In gebruik:',
    update_hamlib: 'Hamlib bijwerken',
    update_hamlib_tip: 'Downloadt Hamlib %1, de versie waarmee dit programma is beproefd, uit de uitgaven van Hamlib en controleert die met SHA256. Ze wordt gebruikt vanaf de volgende start van het programma, zolang Hamlib-bibliotheek leeg is; de huidige bibliotheek blijft waar ze is.',
    revert_update: 'Bijwerken ongedaan maken',
    revert_update_tip: 'Ga vanaf de volgende start van het programma terug naar de bibliotheek die is vervangen.',
    backed_up: 'Reservekopie:',
    backed_up_none: 'geen',
    downloading: 'Downloaden…',
    after_restart: 'In gebruik vanaf de volgende start van het programma.',
    colors: 'Kleuren', decode_highlighting: 'Markering van decodes',
    kind_cq: 'CQ in bericht', kind_my_call: 'Mijn call in bericht', kind_tx: 'Verzonden bericht',
    kind_dxcc: 'Nieuwe DXCC', kind_dxcc_band: 'Nieuwe DXCC op band',
    kind_grid: 'Nieuwe locator', kind_grid_band: 'Nieuwe locator op band',
    kind_call: 'Nieuwe call', kind_call_band: 'Nieuwe call op band',
    kind_continent: 'Nieuw continent', kind_continent_band: 'Nieuw continent op band',
    kind_cq_zone: 'Nieuwe CQ-zone', kind_cq_zone_band: 'Nieuwe CQ-zone op band',
    kind_itu_zone: 'Nieuwe ITU-zone', kind_itu_zone_band: 'Nieuwe ITU-zone op band',
    fg_unset: 'geen tekstkleur', bg_unset: 'geen achtergrondkleur',
    highlighting_tip: 'Zet aan of uit met de vakjes; rechtsklik op een item om de tekst- of achtergrondkleur te wijzigen of te verwijderen, of om het item te herstellen. Versleep items om hun prioriteit te wijzigen: hoger in de lijst gaat voor.\n\nElke tekst- of achtergrondkleur kan ingesteld zijn of niet; niet ingesteld betekent dat dit soort geen kleur geeft en dat items met lagere prioriteit kunnen gelden.',
    foreground_color: 'Tekstkleur ...', unset_foreground: 'Tekstkleur verwijderen',
    background_color: 'Achtergrondkleur ...', unset_background: 'Achtergrondkleur verwijderen',
    reset_item: 'Dit item op standaard terugzetten',
    reset_1: 'Markering terugzetten op standaard 1', reset_2: 'Markering terugzetten op standaard 2',
    reset_tip: 'Zet alle items hierboven terug op hun standaardwaarden en -prioriteiten.',
    rescan_log: 'ADIF-log opnieuw lezen', rescan_log_tip: 'Leest het ADIF-log opnieuw om te weten wat al gewerkt is',
    by_mode: 'Markeren per mode', by_mode_tip: 'Toon nieuwe DXCC-gebieden, locatorvakken en calls per mode.',
    only_fields: 'Alleen locatorvelden gezocht', only_fields_tip: 'Markeer locators alleen als het veld nog niet gewerkt is',
    wae: 'Extra WAE-gebieden opnemen', also_73: 'Ook berichten met 73 of RR73 markeren',
    highlight_orange: 'Oranje markeren:', highlight_blue: 'Blauw markeren:',
    highlight_orange_tip: "Markeert calls of locators met een oranje achtergrond. Scheid ze met komma's; na elke call moet een komma staan.\nEen prefix van twee of drie tekens eindigt op een puntkomma (SP;), en een CQ-doel staat tussen komma's (,EU,).",
    highlight_blue_tip: "Markeert calls of locators met een blauwe achtergrond. Scheid ze met komma's; na elke call moet een komma staan.\nEen prefix van twee of drie tekens eindigt op een puntkomma (SP;), en een CQ-doel staat tussen komma's (,EU,).",
    advanced: 'Geavanceerd', decoding: 'Decodering', depth: 'Snelle fase:', preset: 'Achtergrond:',
    fast: 'Snel', normal: 'Normaal', deep: 'Diep',
    economy: 'Zuinig', recommended: 'Aanbevolen', maximum: 'Maximum',
    band_from: 'Van, Hz:', band_to: 'Tot, Hz:',
    reporting: 'Rapportage', network_services: 'Netwerkdiensten',
    psk: 'Meldingen aan PSK Reporter inschakelen', antenna: 'Antenne:',
    udp_group: 'UDP-server', udp_server: 'UDP-server:', udp_port: 'Poortnummer van de UDP-server:',
    accept_udp: 'UDP-verzoeken accepteren',
    secondary_udp: 'Tweede UDP-server', adif_broadcast_enabled: 'Gelogde verbindingen als ADIF uitzenden',
    server_name: 'Servernaam of IP-adres:', server_port: 'Poortnummer van de server:',
    web_group: 'Webinterface', web_lan: 'Deze pagina openstellen voor het lokale netwerk',
    web_lan_hint: 'De statusregel toont dan het adres voor de andere apparaten. Wie de pagina opent, bestuurt het station, ook het zenden.',
    web_lan_tip: 'Uit: de pagina is er alleen voor deze computer. Aan: ook voor de computers van het lokale netwerk, op het adres van deze computer en dezelfde poort. Gestart met --listen gebruikt het programma het daar genoemde adres en verandert dit niets. De vensterversie biedt de pagina alleen aan zolang dit aan staat.',
    web_names: 'Namen in het netwerk:',
    web_names_tip: 'Namen waarmee de pagina opent naast het adres van deze computer, zoals die van een proxy in het netwerk (ft.lan); meerdere gescheiden door spaties. Met een naam die hier niet staat opent de pagina niet, zodat een site op internet het station niet onder een eigen naam kan bereiken.',
    filter_tab: 'Landenfilter', country_filter_group: 'Landenfilter',
    filter_exclude: 'Uitsluiten: verberg de uitgesloten landen en werk ze nooit',
    filter_hunt: 'Gezocht: toon alleen de gezochte landen',
    filter_continents: 'Alleen de continenten:',
    continents: ['Afrika', 'Antarctica', 'Azië', 'Europa', 'N-Amerika', 'Oceanië', 'Z-Amerika'],
    filter_explained: "Beslist op DXCC-gebied, niet op overeenkomst van tekst. Een land staat op hoogstens één lijst. Een uitgesloten land is verborgen in Bandactiviteit en Rx-frequentie, gaat niet via UDP naar andere programma's en wordt niet gewerkt: de automaat antwoordt het nooit, wat het ook zendt, het komt niet in DX-call en er gaat geen bericht naartoe. De stations ervan zijn uitgesloten waar ze ook werken, naar hun eigen roepletters: zijn de Verenigde Staten uitgesloten, dan ook DL/K1ABC in Duitsland en K1ABC/MM op zee. Gezocht toont alleen de gezochte landen en gaat voor: zet u het uit, dan verbergen de uitsluitingen wat ze eerder verborgen. Gezocht en de continenten verbergen alleen, en kijken naar waar een station werkt: de automaat begint niets met een zo verborgen station, een lopend QSO gaat door, en met de hand kunt u het nog steeds roepen. Ze verbergen ook een decode waarvan het land niet vast te stellen is: vrije tekst of een niet-opgeloste call <...>.",
    find_country: 'Typ om een land te zoeken…',
    show_all: 'Alle', show_excluded: 'Uitgesloten: %1', show_wanted: 'Gezocht: %1',
    untick_shown: 'Getoonde uitvinken',
    col_exclude: 'Uitsluiten', col_hunt: 'Gezocht', col_country: 'Land',
    exclude_country: 'Uitsluiten: %1', hunt_country: 'Gezocht: %1',
    not_in_cty: '%1 — niet in cty.dat',
    no_cty: 'Er is geen cty.dat, dus er zijn geen landen om aan te vinken en het filter kan ze niet onderscheiden.',
    hunt_empty: 'Gezocht doet niets zolang er geen land is aangevinkt.',
    quick_exclude: 'Uitsluiten (%1)',
    quick_exclude_tip: 'Verberg de uitgesloten landen en werk ze nooit. De lijsten staan in Instellingen, Landenfilter.',
    quick_hunt: 'Gezocht (%1)',
    quick_hunt_tip: 'Toon alleen de gezochte landen. Uitgezet blijven de uitsluitingen zoals ze zijn.',
    quick_continents: 'Continenten:',
    quick_continents_tip: 'Toon alleen de ingedrukte continenten; is er geen ingedrukt, dan alle.',
    site_tab: 'Awardsite', callbook_tab: 'Callbook', automation_tab: 'Automatisering', site_enabled: "Gelogde QSO's naar uahamaward.com sturen",
    websocket_port: 'WebSocket-poort:',
    language_tab: 'Taal', language: 'Taal van de interface:',
    off: 'uit',
    qrz_user: 'QRZ.com-gebruiker:', password: 'Wachtwoord:',
    config_dir: 'Instellingen, log en cty.dat staan in %1',
    receiving: 'Ontvangst', playback: 'Opnamen worden afgespeeld', monitor_off: 'Geen ontvangst',
    tx_status: 'Tx: %1', last_tx: 'Laatste Tx: %1', simulated: '(een opname: er gaat niets uit)',
    rig_none_status: 'Set: geen', rig_connected: 'Set: %1 MHz', rig_off: 'Set: geen verbinding',
    clipping: 'oversturing %1 %',
    filter_status: 'Filter: %1 (%2 verborgen)',
    status_hunting: 'gezocht %1', status_excluding: 'uitgesloten %1',
    site_connected: 'UaHam: verbonden, %1 verzonden', site_waiting: 'UaHam: wacht op %1', site_unsent: ', %1 nog niet verzonden',
    connected_on_port: 'verbonden op poort %1', waiting_on_port: 'wacht op een browser op poort %1',
    site_error: 'fout: %1',
    add_qrz: 'Voeg een QRZ.com-account toe onder Instellingen → Callbook om te zien wie dit is.',
    open_qrz: 'Openen op qrz.com', qrz_failed: 'QRZ.com: %1',
    logged: 'QSO met %1 gelogd', logged_simulated: 'QSO met %1 compleet (een opname: niet gelogd)',
    playback_done: 'Opnamen afgespeeld',
    new_entity: 'nieuw land', new_square: 'nieuw vak', worked_before: 'al gewerkt',
    cq_elsewhere: 'een CQ voor anderen', background_wave: 'gevonden na de uiterste antwoordtijd',
    low_confidence: 'gevonden door een deel als bekend aan te nemen, en past slecht bij het signaal',
    doubt_square: 'het vak ligt niet in het land van de call: hoogstwaarschijnlijk heeft niemand dit gezonden',
    doubt_no_country: 'geen land heeft deze call: hoogstwaarschijnlijk heeft niemand dit gezonden',
    doubt_hash_square: 'een vak van een call die alleen als hash is gehoord: hoogstwaarschijnlijk heeft niemand dit gezonden',
    doubt_rover: 'een rover, /R, werkt in VHF-contesten, niet op deze band: hoogstwaarschijnlijk heeft niemand dit gezonden',
    doubt_free_text: 'vrije tekst van dertien tekens zonder spatie: hoogstwaarschijnlijk heeft niemand dit gezonden',
    doubt_telemetry: 'telemetrie, die vrijwel nooit wordt gezonden: hoogstwaarschijnlijk heeft niemand dit gezonden',
    doubt_contest: 'een contestuitwisseling van een verder niet gehoorde call: buiten een contest heeft hoogstwaarschijnlijk niemand dit gezonden',
    doubt_hash_fox: 'een DXpeditiebericht van een Fox die alleen als hash is gehoord: hoogstwaarschijnlijk heeft niemand dit gezonden',
    set_call: 'Vul Mijn call en Mijn locator in bij Instellingen.',
  },
};

// The browser's language, the page's until the page or the window sets one for both: the
// language is the engine's setting, as all settings are (the owner, 2026-12-18).
const browserLang = Object.keys(STRINGS).find((l) => navigator.language.split('-')[0] === l) ?? 'en';
let lang = browserLang;

function t(key, ...args) {
  let s = STRINGS[lang][key] ?? STRINGS.en[key] ?? key;
  if (typeof s === 'function') return s(...args);
  args.forEach((a, i) => { s = s.replace('%' + (i + 1), a); });
  return s;
}

function setLang(chosen) {
  if (chosen === lang) return;
  lang = chosen;
  translate();
}

function translate() {
  document.documentElement.lang = lang;
  for (const el of document.querySelectorAll('[data-i18n]')) el.textContent = t(el.dataset.i18n);
  // A tip of several keys has them line by line.
  for (const el of document.querySelectorAll('[data-i18n-title]')) el.title = el.dataset.i18nTitle.split(' ').map(t).join('\n');
  for (const el of document.querySelectorAll('[data-i18n-aria]')) el.setAttribute('aria-label', t(el.dataset.i18nAria));
  for (const row of txRows) row.radio.setAttribute('aria-label', t('next_tx', row.radio.value));
  if (items) renderHighlighting();
  if (lists) renderCountries();
  fillCqDxFrom();
  if (view) renderAll();
}

// ---------------------------------------------------------------- the connection

let view = null;     // the engine's View: the whole state on joining, then kept up by the events
let socket = null;

function connect() {
  const ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/ws`);
  ws.binaryType = 'arraybuffer';
  ws.onopen = () => { $('offline').hidden = true; };
  ws.onmessage = (m) => {
    if (typeof m.data !== 'string') { spectrumLine(new Uint8Array(m.data)); return; }
    const msg = JSON.parse(m.data);
    if (msg && msg.view) { view = msg.view; renderAll(); return; }
    if (view) event(msg);
  };
  ws.onclose = () => {
    socket = null;
    $('offline').hidden = false;
    setTimeout(connect, 2000);
  };
  socket = ws;
}

function send(command) {
  if (socket && socket.readyState === WebSocket.OPEN) socket.send(JSON.stringify(command));
}

// Every key and click on the page restarts the Tx watchdog; the engine is told at most once a
// second.
let activityAt = 0;
function activity() {
  const now = Date.now();
  if (now - activityAt < 1000) return;
  activityAt = now;
  send('activity');
}

// ---------------------------------------------------------------- events

const BAND_ACTIVITY_LINES = 1000;
const RX_FREQUENCY_LINES = 300;
const HIGHLIGHTED_PERIODS = 100;
const ALERT_LOG = 500;

// One event of the engine, as `fts_engine::View::apply` takes it, and what it changes on the page.
function event(msg) {
  const kind = typeof msg === 'string' ? msg : Object.keys(msg)[0];
  const data = typeof msg === 'string' ? null : msg[kind];
  switch (kind) {
    case 'started':
      view.running = true;
      view.version = data.version;
      view.settings = data.settings;
      view.config_dir = data.config_dir;
      view.band_activity = [];
      view.rx_frequency = [];
      renderAll();
      break;
    case 'settings': view.settings = data; renderSettings(); renderRig(); renderPwr(); renderHeardBy(); break;
    case 'devices': view.devices = data; fillDevices(); break;
    case 'listening': view.listening = data; renderListening(); break;
    case 'period': view.period = data; break;
    case 'decoding': view.decoding = data; renderDecoding(); break;
    case 'decode':
      if (data.band_activity) {
        view.band_activity.push(data);
        trim(view.band_activity, BAND_ACTIVITY_LINES);
        bandActivityLines($('band-activity'), data);
      }
      if (data.rx_window) {
        view.rx_frequency.push({ decode: data });
        trim(view.rx_frequency, RX_FREQUENCY_LINES);
        append($('rx-frequency'), decodeLine(data), RX_FREQUENCY_LINES);
      }
      break;
    case 'level': view.level = data; renderLevel(); break;
    case 'rig': view.rig = data; renderRig(); renderMeters(); renderRadio(); break;
    case 'rigs': view.rigs = data; fillRigs(); renderRadio(); break;
    case 'qso': view.qso = data; renderQso(); break;
    case 'transmit':
      if (data.on) {
        view.transmitting = data;
        lastTx = data.text;
        renderLastTx();
        view.rx_frequency.push({ transmit: data });
        trim(view.rx_frequency, RX_FREQUENCY_LINES);
        append($('rx-frequency'), txLine(data), RX_FREQUENCY_LINES);
      } else {
        view.transmitting = null;
      }
      renderTx();
      break;
    case 'tuning': view.tuning = data; renderTune(); renderTx(); break;
    case 'logged':
      view.logged.push(data);
      say(t(data.simulated ? 'logged_simulated' : 'logged', data.call), 'info');
      break;
    case 'hidden': view.hidden = data; renderUaham(); break;
    case 'countries': view.countries = data; renderCountries(); break;
    case 'ignored': view.ignored = data; renderIgnored(); break;
    case 'alert': playTones(data.tones); break;
    case 'alert_log':
      view.alert_log = (view.alert_log || []).concat(data);
      trim(view.alert_log, ALERT_LOG);
      renderAlertLog();
      break;
    case 'site': view.site = data; renderUaham(); break;
    case 'clock': view.clock = data; renderClock(); break;
    case 'qrz': view.qrz = data; renderQrz(); break;
    case 'heard_by': view.heard_by = data; renderHeardBy(); break;
    // As `View::apply`: the colours of a callsign for the same decodes replace those it had;
    // "CLEARALL!" takes all away, and those of a period alone go when it is long gone.
    case 'highlight':
      if (data.call === 'CLEARALL!') view.highlights = [];
      else {
        view.highlights = view.highlights.filter((h) => h.call.toUpperCase() !== data.call.toUpperCase() || h.period !== data.period);
        if (data.background || data.foreground) view.highlights.push(data);
        const periods = view.highlights.filter((h) => h.period != null);
        if (periods.length > HIGHLIGHTED_PERIODS) view.highlights.splice(view.highlights.indexOf(periods[0]), 1);
      }
      recolour();
      break;
    case 'cleared':
      if (data !== 1) { view.band_activity = []; $('band-activity').replaceChildren(); }
      if (data !== 0) { view.rx_frequency = []; $('rx-frequency').replaceChildren(); }
      break;
    case 'playback_done': say(t('playback_done'), 'info'); break;
    case 'folder':
      if (browsing) {
        browsing.folder = data;
        browsing.picked = null;
        renderFolder();
      }
      break;
    case 'call3_has':
      $('call3-ask').textContent = t('call3_replace', data);
      if (!$('call3-dialog').open) $('call3-dialog').showModal();
      break;
    case 'notice':
      view.notices.push(data);
      say(data.text, data.level);
      break;
    case 'free_choice':
      say(freeChoiceText(data), data.to == null ? 'warning' : 'info');
      break;
    case 'stopped':
      view.running = false;
      view.transmitting = null;
      view.decoding = false;
      view.listening = 'off';
      renderAll();
      break;
  }
}

function trim(list, limit) {
  while (list.length > limit) list.shift();
}

// What chose the Tx frequency, and why: "Auto", Auto CQ's turn, "Keep Tx on a quiet frequency".
function freeChoiceText(c) {
  const who = t({ auto: 'free_freq_auto', turn: 'auto_cq', keep: 'free_freq_follow' }[c.cause]);
  if (c.to == null) return t('free_none', who, c.range[0], c.range[1]);
  const how = c.to === c.from ? 'stays' : 'moved';
  return t(`free_${how}_${c.by}`, who, c.from, c.to);
}

function say(text, level) {
  const n = $('st-notice');
  n.textContent = text;
  n.title = text;
  n.className = 'notice ' + (level || '');
}

// ---------------------------------------------------------------- the two windows

const MODE_MARK = { FT8: '~', FT4: '+' };

function cell(text, cls) {
  const s = document.createElement('span');
  s.textContent = text;
  if (cls) s.className = cls;
  return s;
}

// `numbered` for Band Activity: the line's number in its period first.
function decodeLine(d, numbered = false) {
  const el = document.createElement('div');
  el.className = 'line';
  el.dataset.period = d.period;
  el.dataset.text = d.text;
  el.colours = d.marks.colours;
  if (d.wave === 'background') el.classList.add('background');
  if (d.marks.worked) el.classList.add('worked');
  if (d.marks.cq_elsewhere) el.classList.add('dim');

  const msg = cell('', 'msg');
  // The words "Highlight orange:" and "Highlight blue:" paint, white on their colour.
  const wanted = new Map(d.marks.wanted || []);
  d.text.split(' ').forEach((word, i) => {
    if (i) msg.append(' ');
    msg.append(wanted.has(word) ? cell(word, 'wanted ' + wanted.get(word)) : word);
  });
  // `?` for a message that fits the signal poorly, and for one that most likely nobody sent,
  // while that doubt holds; printed before the number: `? a1`.
  const guess = d.low_confidence || d.marks.held ? '?' : '';
  const ap = [guess, d.apriori != null ? `a${d.apriori}` : ''].filter(Boolean).join(' ');
  if (ap) msg.append(cell(`  ${ap}`, 'ap'));
  // The flag, the country, the mark of a new square and the distance, each in its column whether
  // the line has it or not. The continent or zone stands in place of the country when one of them
  // coloured the line.
  const flag = cell('', d.marks.flag ? `flag flag-${d.marks.flag}` : '');
  const name = d.marks.note || d.marks.country || '';
  const country = cell(name, d.marks.new_entity ? 'info country badge entity' : 'info country');
  if (name) country.title = name;
  const square = cell(d.marks.new_square ? '■' : '', d.marks.new_square ? 'badge square' : '');
  const km = cell(d.marks.km != null ? `${Math.round(d.marks.km)} km` : '', 'info km');
  if (numbered) el.append(cell(d.number != null ? String(d.number) : '', 'info num'));
  el.append(
    cell(d.time), cell(String(d.snr), 'snr'), cell(d.dt.toFixed(1), 'dt'), cell(String(d.freq), 'freq'),
    cell(MODE_MARK[d.mode] || ''), msg, cell('', 'queue'), flag, country, square, km,
  );
  if (d.caller) {
    el.dataset.caller = d.caller;
    markQueue([el]);
  }

  const notes = [];
  if (d.marks.new_entity) notes.push(t('new_entity'));
  if (d.marks.new_square) notes.push(t('new_square'));
  if (d.marks.worked) notes.push(t('worked_before'));
  if (d.marks.cq_elsewhere) notes.push(t('cq_elsewhere'));
  if (d.wave === 'background') notes.push(t('background_wave'));
  if (d.low_confidence) notes.push(t('low_confidence'));
  if (d.marks.held && d.marks.doubt) notes.push(t(`doubt_${d.marks.doubt}`));
  if (notes.length) el.title = notes.join('; ');

  el.addEventListener('dblclick', () => send({ call: d.id }));
  el.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    openMenu(e.clientX, e.clientY, d.id);
  });
  colour(el);
  return el;
}

// The menu of a decode: "Ignore station".
let menuFor = null;
function openMenu(x, y, id) {
  const menu = $('line-menu');
  menuFor = id;
  menu.hidden = false;
  const w = menu.offsetWidth, h = menu.offsetHeight;
  menu.style.left = Math.min(x, window.innerWidth - w - 4) + 'px';
  menu.style.top = Math.min(y, window.innerHeight - h - 4) + 'px';
  $('ignore-station').focus();
}

function closeMenu() {
  $('line-menu').hidden = true;
  menuFor = null;
}

function txLine(tx) {
  const el = document.createElement('div');
  el.className = 'line';
  el.dataset.period = tx.period;
  el.colours = tx.colours;
  el.append(
    cell(tx.time), cell('Tx', 'snr'), cell('', 'dt'), cell(String(tx.freq), 'freq'),
    cell(MODE_MARK[view.settings.mode] || ''), cell(tx.text, 'msg'),
    cell(tx.simulated ? t('simulated') : '', 'info rest'),
  );
  colour(el);
  return el;
}

// A decode in Band Activity, after the line between periods when it is the first of its period
// there.
function bandActivityLines(box, d) {
  if (d.separator) {
    const line = document.createElement('div');
    line.className = 'separator';
    line.dataset.period = d.period;
    line.textContent = d.separator;
    append(box, line, BAND_ACTIVITY_LINES);
  }
  append(box, decodeLine(d, true), BAND_ACTIVITY_LINES);
}

// Whether a window follows its new lines down: it does until the operator scrolls it up, and
// again once they scroll it back to its bottom. Its scrolling says so, not where it stands when a
// line comes: a window made lower, by the waterfall shown again or a smaller browser, is no longer
// at its bottom, and still follows.
const following = new WeakMap();

function follow(box) {
  following.set(box, box.scrollHeight - box.scrollTop - box.clientHeight < 8);
}

// Add a line at the bottom, following it down while the window follows.
function append(box, el, limit) {
  const last = box.lastElementChild;
  if (last && last.dataset.period !== el.dataset.period) el.classList.add('period-start');
  box.append(el);
  while (box.childElementCount > limit) box.firstElementChild.remove();
  if (following.get(box) ?? true) box.scrollTop = box.scrollHeight;
}

function renderWindows() {
  const band = $('band-activity');
  const rx = $('rx-frequency');
  band.replaceChildren();
  rx.replaceChildren();
  for (const d of view.band_activity) bandActivityLines(band, d);
  for (const line of view.rx_frequency) {
    append(rx, line.decode ? decodeLine(line.decode) : txLine(line.transmit), RX_FREQUENCY_LINES);
  }
  band.scrollTop = band.scrollHeight;
  rx.scrollTop = rx.scrollHeight;
}

const TEXT = [0xd8, 0xe0, 0xea]; // the dark look's --text
const rgb = (c) => `rgb(${c[0]}, ${c[1]}, ${c[2]})`;
// A colour of the look the page is in, from the stylesheet.
const css = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const mix = (a, b, f) => a.map((x, i) => Math.round(x + (b[i] - x) * f));

// The colour of the text of a line the settings' "Colors" tab colours: its own, else one that
// reads on the line's background, black on a pale colour and the dark look's text on a dark one;
// on no background the page's own. As the window's `ink`.
function ink(fg, bg) {
  if (fg) return fg;
  if (!bg) return null;
  return (0.299 * bg[0] + 0.587 * bg[1] + 0.114 * bg[2]) / 255 > 0.5 ? [0, 0, 0] : TEXT;
}

// A line in the colours the engine gave it from the settings' "Colors" tab, or in those a program
// on UDP asked for a callsign in it.
function colour(el) {
  let { foreground, background } = el.colours || {};
  const text = el.dataset.text;
  if (text) {
    const words = text.replace(/[<>]/g, '').toUpperCase().split(/\s+/);
    // The last asked of the colours for every period and for this line's.
    const period = Number(el.dataset.period);
    const h = view.highlights.findLast((x) => (x.period == null || x.period === period) && words.includes(x.call.toUpperCase()));
    if (h) {
      background = h.background || background;
      foreground = h.foreground || foreground;
    }
  }
  const fg = ink(foreground, background);
  el.classList.toggle('lit', !!background);
  el.style.backgroundColor = background ? rgb(background) : '';
  el.style.color = fg ? rgb(fg) : '';
  el.style.setProperty('--ink', background ? rgb(fg || TEXT) : '');
  // As far from the text colour towards the background as still reads, as in the window.
  el.style.setProperty('--faint', background ? rgb(mix(fg || TEXT, background, 0.3)) : '');
}

function recolour() {
  for (const el of document.querySelectorAll('.lines .line')) colour(el);
}

// ---------------------------------------------------------------- the waterfall

// As the window shows it (`waterfall.rs`): "Start" at the left edge, "Bins/Pixel" bins of
// 12000/16384 Hz to a column, in the palette the settings name. The palettes are the engine's
// (`fts_engine::palette`), from the server.
const SPECTRUM_BIN_HZ = 12000 / 16384;
const waterfall = $('waterfall');
const wctx = waterfall.getContext('2d');
const spec2d = $('spec2d');
let palettes = null; // name → 256 colours, r g b each, sorted by name
const lines = [];    // the lines received, newest last, {bins, stamp}, to draw again when what is shown changes
let stamp = null;    // the stamp of the line that comes next, the first of a period
let graph = null;    // the latest spectrum under the waterfall
let hoverX = null;   // where the mouse is over the picture
const PICTURE = 180; // the height of the waterfall and the spectrum under it
const LINES_KEPT = PICTURE * 1.5; // enough for the most lines a screen's scale gives the waterfall
const STAMP_PX = 11; // the height of a stamp's text
let fall = { rows: PICTURE, k: 1 }; // the waterfall's lines, and how many of them to a CSS pixel
let drawn = null;    // what the canvas shows
let row = null;      // one line of the canvas, reused

const GRAY = Uint8Array.from({ length: 768 }, (_, i) => Math.floor(i / 3));

async function loadPalettes() {
  try {
    const list = await (await fetch('/palettes.json')).json();
    palettes = new Map(list.map(([name, hex]) => [
      name, Uint8Array.from({ length: 768 }, (_, i) => parseInt(hex.substr(i * 2, 2), 16)),
    ]));
    const select = $('wf-palette');
    select.replaceChildren(...list.map(([name]) => new Option(name, name)));
    if (view) { drawn = null; setupWaterfall(); }
  } catch {
    setTimeout(loadPalettes, 2000);
  }
}

function colours() {
  if (!palettes) return GRAY;
  return palettes.get(view.settings.waterfall.palette) || palettes.get('Default') || GRAY;
}

// What the columns show: `columns` of `hpp` Hz from `start`.
function span() {
  const w = view.settings.waterfall;
  return {
    columns: Math.max(1, Math.round(waterfall.clientWidth)),
    start: w.start_hz,
    hpp: w.bins_per_pixel * SPECTRUM_BIN_HZ,
  };
}

// The brightness of each column: the mean of the bins whose frequencies fall in it, or the
// nearest bin to a column narrower than a bin; dark past the last bin (`Span::columns`).
function columns(bins, sp, hz) {
  const out = new Uint8Array(sp.columns);
  for (let x = 0; x < sp.columns; x++) {
    const a = sp.start + x * sp.hpp;
    const b = a + sp.hpp;
    const first = Math.ceil(a / hz);
    const end = Math.min(Math.ceil(b / hz), bins.length);
    if (Math.ceil(b / hz) <= first) {
      out[x] = bins[Math.round((a + b) / 2 / hz)] ?? 0;
      continue;
    }
    let sum = 0;
    for (let k = first; k < end; k++) sum += bins[k];
    out[x] = end > first ? Math.round(sum / (end - first)) : 0;
  }
  return out;
}

function paint(data, at, values, pal) {
  for (let x = 0; x < values.length; x++) {
    const v = values[x] * 3;
    const p = at + x * 4;
    data[p] = pal[v];
    data[p + 1] = pal[v + 1];
    data[p + 2] = pal[v + 2];
    data[p + 3] = 255;
  }
}

// The waterfall's lines in `height` CSS pixels, each a whole number of the screen's own pixels
// tall: on a screen scaled by 125 % one line in four would be two of its pixels tall and the
// others one, and every line would grow and shrink on its way down. `k` lines to a CSS pixel.
function fallRows(height) {
  const dpr = window.devicePixelRatio || 1;
  const tall = Math.max(1, Math.round(dpr));
  return { rows: Math.floor(height * dpr / tall), k: dpr / tall };
}

// The canvas a column a pixel wide, all the lines drawn again when the start, compression,
// palette, width or the screen's scale is new; and the scale and the controls under it.
function setupWaterfall() {
  if (!view) return;
  // "View" > "Wide Graph", one setting for the page and the window: hidden, the waterfall is not
  // drawn, and shown again, all its lines are drawn anew.
  const hidden = !!view.settings.waterfall.hidden;
  $('wide-graph').checked = !hidden;
  $('waterfall-box').hidden = hidden;
  if (hidden) {
    drawn = null;
    return;
  }
  const sp = span();
  const w = view.settings.waterfall;
  // "Spec n %" of the picture for the spectrum under the waterfall.
  const specH = Math.round(PICTURE * Math.min(100, w.spec_percent || 0) / 100);
  const fallH = PICTURE - specH;
  const f = fallRows(fallH);
  const key = JSON.stringify([sp, view.hz_per_bin, w.palette, !!palettes, f, w.timestamp]);
  if (key !== drawn) {
    drawn = key;
    fall = f;
    waterfall.width = sp.columns;
    waterfall.height = f.rows;
    waterfall.style.height = `${f.rows / f.k}px`;
    // Its top on a whole pixel of the screen too: across two of them, the screen would show some
    // lines twice and others not at all.
    const dpr = window.devicePixelRatio || 1;
    waterfall.style.transform = '';
    const top = waterfall.getBoundingClientRect().top * dpr;
    waterfall.style.transform = `translateY(${(Math.round(top) - top) / dpr}px)`;
    spec2d.width = sp.columns;
    spec2d.height = specH;
    spec2d.style.height = `${specH}px`;
    spec2d.hidden = specH === 0;
    row = wctx.createImageData(sp.columns, 1);
    const all = wctx.createImageData(sp.columns, Math.max(1, f.rows));
    const pal = colours();
    const dark = new Uint8Array(sp.columns);
    for (let y = 0; y < f.rows; y++) {
      const line = lines[lines.length - 1 - y];
      paint(all.data, y * sp.columns * 4, line ? columns(line.bins, sp, view.hz_per_bin) : dark, pal);
    }
    wctx.putImageData(all, 0, 0);
    for (let y = 0; y < f.rows; y++) {
      const line = lines[lines.length - 1 - y];
      if (line && line.stamp) drawStamp(line.stamp, y);
    }
    drawGraph();
  }
  drawScale();
  renderWaterfallControls();
}

// "Time stamp": the start and band of a period, over its first line at `y`. Its letters are
// measured in CSS pixels, however many lines go to one.
function drawStamp(text, y) {
  const where = view.settings.waterfall.timestamp;
  if (where === 'off') return;
  wctx.save();
  wctx.scale(1, fall.k);
  wctx.font = `${STAMP_PX}px system-ui, sans-serif`;
  wctx.fillStyle = '#fff';
  wctx.textBaseline = 'bottom';
  wctx.textAlign = where === 'right' ? 'right' : 'left';
  wctx.fillText(text, where === 'right' ? waterfall.width - 5 : 5, y / fall.k);
  wctx.restore();
}

// The spectrum under the waterfall: green, "Linear Avg" yellow.
function drawGraph() {
  if (spec2d.hidden) return;
  const ctx = spec2d.getContext('2d');
  const W = spec2d.width;
  const H = spec2d.height;
  ctx.fillStyle = '#000';
  ctx.fillRect(0, 0, W, H);
  if (!graph || !view) return;
  const values = columns(graph, span(), view.hz_per_bin);
  ctx.strokeStyle = view.settings.waterfall.spec === 'linear_avg' ? '#ff0' : '#0f0';
  ctx.lineWidth = 1;
  ctx.beginPath();
  for (let x = 0; x < values.length; x++) {
    const y = Math.max(0, H - (values[x] / 255) * H);
    if (x) ctx.lineTo(x + 0.5, y); else ctx.moveTo(x + 0.5, y);
  }
  ctx.stroke();
}

// "Bars": the Rx and Tx frequencies, their signal wide, down the picture; at the mouse a signal's
// width with "Bars", the frequency under it with "Freq".
function drawOverlay() {
  const c = $('wf-overlay');
  const w = c.clientWidth;
  c.width = w;
  c.height = PICTURE;
  c.style.height = `${PICTURE}px`;
  const ctx = c.getContext('2d');
  ctx.clearRect(0, 0, w, PICTURE);
  if (!view) return;
  const s = view.settings;
  const sp = span();
  const hz0 = sp.start;
  const hz1 = sp.start + sp.columns * sp.hpp;
  const x = (hz) => ((hz - hz0) / (hz1 - hz0)) * w;
  const width = s.mode === 'FT4' ? 83.3 : 50;
  const bar = (at, colour) => {
    ctx.strokeStyle = colour;
    ctx.beginPath();
    ctx.moveTo(Math.round(at) + 0.5, 0);
    ctx.lineTo(Math.round(at) + 0.5, PICTURE);
    ctx.stroke();
  };
  if (s.waterfall.bars) {
    for (const [hz, colour] of [[s.rx_hz, '#2fbf5c'], [s.tx_hz, '#ff5a4f']]) {
      bar(x(hz), colour);
      bar(x(hz + width), colour);
    }
  }
  if (hoverX == null) return;
  if (s.waterfall.bars) {
    bar(hoverX, 'rgba(255,255,255,0.5)');
    bar(hoverX + x(hz0 + width), 'rgba(255,255,255,0.5)');
  }
  if (s.waterfall.freq) {
    ctx.font = '11px system-ui, sans-serif';
    ctx.fillStyle = '#fff';
    ctx.textBaseline = 'top';
    ctx.textAlign = 'left';
    ctx.fillText(`${Math.round(hz0 + (hoverX / w) * (hz1 - hz0))} Hz`, hoverX + 4, 2);
  }
}

// A binary frame: 0x01, then the brightness of each bin from 0 Hz up; 0x02,
// the spectrum under the waterfall for that line, a height a bin; 0x03, the stamp of the line
// that comes next, as UTF-8.
function spectrumLine(frame) {
  if (frame[0] === 3) { stamp = new TextDecoder().decode(frame.subarray(1)); return; }
  if (frame[0] === 2) { graph = frame.subarray(1); if (!$('waterfall-box').hidden) drawGraph(); return; }
  if (frame[0] !== 1) return;
  const bins = frame.subarray(1);
  lines.push({ bins, stamp });
  stamp = null;
  if (lines.length > LINES_KEPT) lines.shift();
  // Hidden ("Wide Graph" off), the waterfall is not drawn; shown again, it is drawn anew.
  if ($('waterfall-box').hidden) return;
  if (!view || !row) return;
  paint(row.data, 0, columns(bins, span(), view.hz_per_bin), colours());
  wctx.drawImage(waterfall, 0, 1);
  wctx.putImageData(row, 0, 0);
  // A stamp is written over the lines of its period once there are enough of them for its text;
  // then it moves down with them.
  const under = Math.round(STAMP_PX * fall.k);
  const stamped = lines[lines.length - 1 - under];
  if (stamped && stamped.stamp) drawStamp(stamped.stamp, under);
}

function hzAt(clientX, el) {
  const r = el.getBoundingClientRect();
  const f = Math.min(1, Math.max(0, (clientX - r.left) / r.width));
  const sp = span();
  return Math.round(sp.start + f * sp.columns * sp.hpp);
}

// On the waterfall a click sets Rx, Shift or the right button sets Tx, Ctrl both. A transmission
// under way moves to the Tx frequency picked here at once.
function clickFrequency(e) {
  if (!view) return;
  e.preventDefault();
  const hz = hzAt(e.clientX, e.currentTarget);
  const tx = e.shiftKey || e.button === 2;
  if (e.ctrlKey || !tx) send({ rx_frequency: hz });
  if (e.ctrlKey || tx) send({ tx_frequency_now: hz });
}

// The scale's steps: a tick at least 20 pixels from the next, a number at least 120 (`ticks`).
function ticks(hpp) {
  const far = (hz, px) => hz / hpp >= px;
  const tick = [50, 100, 200, 500, 1000].find((hz) => far(hz, 20)) ?? 1000;
  const number = [100, 200, 500, 1000, 2000, 5000].find((hz) => hz % tick === 0 && far(hz, 120)) ?? 5000;
  return [tick, number];
}

function drawScale() {
  const c = $('scale');
  const dpr = window.devicePixelRatio || 1;
  const w = c.clientWidth;
  const h = c.clientHeight;
  c.width = Math.round(w * dpr);
  c.height = Math.round(h * dpr);
  const ctx = c.getContext('2d');
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.fillStyle = css('--scale-bg');
  ctx.fillRect(0, 0, w, h);
  if (!view) return;
  const sp = span();
  const hz0 = sp.start;
  const hz1 = sp.start + sp.columns * sp.hpp;
  const x = (hz) => ((hz - hz0) / (hz1 - hz0)) * w;
  const width = view.settings.mode === 'FT4' ? 83.3 : 50;
  ctx.fillStyle = '#2fbf5c';
  ctx.fillRect(x(view.settings.rx_hz), h - 7, Math.max(2, x(view.settings.rx_hz + width) - x(view.settings.rx_hz)), 3);
  ctx.fillStyle = '#ff5a4f';
  ctx.fillRect(x(view.settings.tx_hz), h - 4, Math.max(2, x(view.settings.tx_hz + width) - x(view.settings.tx_hz)), 3);
  ctx.strokeStyle = css('--tick');
  ctx.fillStyle = css('--tick-text');
  ctx.font = '11px system-ui, sans-serif';
  ctx.textAlign = 'center';
  const [tick, number] = ticks(sp.hpp);
  for (let f = Math.ceil(hz0 / tick) * tick; f <= hz1; f += tick) {
    const big = f % number === 0;
    ctx.beginPath();
    ctx.moveTo(x(f) + 0.5, h - 8);
    ctx.lineTo(x(f) + 0.5, h - (big ? 14 : 11));
    ctx.stroke();
    if (big) ctx.fillText(String(f), x(f), 10);
  }
  drawOverlay();
}

// The row of controls under the waterfall, hidden and shown with the "Controls" box.
function renderWaterfallControls() {
  const w = view.settings.waterfall;
  $('wf-controls').checked = w.controls;
  $('wf-row').hidden = !w.controls;
  $('wf-row2').hidden = !w.controls;
  $('wf-stamp').value = w.timestamp;
  $('wf-bars').checked = w.bars;
  $('wf-freq').checked = w.freq;
  $('wf-spec').value = w.spec;
  setIfIdle($('wf-smooth'), w.smooth);
  setIfIdle($('wf-spec-percent'), w.spec_percent);
  setIfIdle($('wf-spec-gain'), w.spec_gain);
  setIfIdle($('wf-spec-zero'), w.spec_zero);
  for (const id of ['wf-spec-gain', 'wf-spec-zero']) $(id).title = `${t(id === 'wf-spec-gain' ? 'spec_gain' : 'spec_zero')}: ${$(id).value}`;
  setIfIdle($('wf-start'), w.start_hz);
  setIfIdle($('wf-bpp'), w.bins_per_pixel);
  setIfIdle($('wf-avg'), w.average);
  $('wf-palette').value = w.palette;
  $('wf-flatten').checked = w.flatten;
  setIfIdle($('wf-gain'), w.gain);
  setIfIdle($('wf-zero'), w.zero);
  for (const id of ['wf-gain', 'wf-zero']) $(id).title = `${t(id === 'wf-gain' ? 'gain_tip' : 'zero_tip')}: ${$(id).value}`;
}

// A control set: the settings the engine has, with it changed. A number goes when it is set, at
// Enter or on leaving the box; a slider when it is let go.
function sendWaterfall(change) {
  if (view) send({ waterfall: { ...view.settings.waterfall, ...change } });
}

// ---------------------------------------------------------------- the controls

// The window's title: the program, its version, and who made it.
function entitle() {
  document.title = `FT Station ${view.version} by UR3PKI`;
}

function renderAll() {
  entitle();
  renderSettings();
  renderListening();
  renderWindows();
  renderLevel();
  renderRig();
  renderMeters();
  // What went out last, as the window's status bar says it: the last of it Rx Frequency has.
  const sent = view.rx_frequency.filter((l) => l.transmit).pop();
  if (sent) lastTx = sent.transmit.text;
  renderLastTx();
  renderQso();
  renderTune();
  renderDecoding();
  renderPwr();
  renderTx();
  renderUaham();
  renderClock();
  renderQrz();
  renderHeardBy();
  renderIgnored();
  renderAlertLog();
  fillDevices();
  if (!view.settings.my_call) say(t('set_call'), 'warning');
  else if (view.notices.length) {
    const n = view.notices[view.notices.length - 1];
    say(n.text, n.level);
  }
}

function setIfIdle(input, value) {
  if (document.activeElement !== input) input.value = value;
}

function renderSettings() {
  const s = view.settings;
  setLang(s.lang || browserLang);
  // "View" > "Use Dark Style", the window's look too; the scales drawn in the page's colours are
  // drawn again in the new ones.
  const light = s.dark_style === false;
  $('dark-style').checked = !light;
  if (document.documentElement.classList.contains('light') !== light) {
    document.documentElement.classList.toggle('light', light);
    drawScale();
    drawPwrScale();
    renderLevel();
  }
  $('tx5-macros').replaceChildren(new Option(''), ...(s.macros || []).map((m) => new Option(m)));
  const pick = (name, value) => {
    for (const r of document.querySelectorAll(`input[name=${name}]`)) r.checked = r.value === value;
  };
  pick('menu-mode', s.mode);
  const band = $('band');
  band.replaceChildren();
  let found = false;
  for (const f of view.frequencies.filter((f) => f.mode === s.mode)) {
    const o = new Option(`${f.band}  ${(f.hz / 1e6).toFixed(3)}`, String(f.hz));
    if (f.hz === s.dial_hz) { o.selected = true; found = true; }
    band.add(o);
  }
  if (!found) {
    band.add(new Option('—', ''), 0);
    band.value = '';
  }
  setIfIdle($('dial'), (s.dial_hz / 1e6).toFixed(6));
  setIfIdle($('rx-hz'), s.rx_hz);
  setIfIdle($('tx-hz'), s.tx_hz);
  $('hold-tx').checked = s.hold_tx;
  renderCqOnly();
  pick('menu-save', s.save.periods);
  $('save-remove').checked = s.save.remove_after_30_days;
  pick('menu-all-txt', s.save.all_txt);
  pick('menu-depth', s.decoding.depth);
  // "Enable AP" is for FT8 alone: the FT4 decoder tries what the QSO allows anyway.
  $('ap').checked = s.decoding.ap;
  $('ap-label').hidden = s.mode !== 'FT8';
  $('agcc').checked = s.decoding.agcc;
  $('auto-cq').checked = s.automation === 'auto_cq';
  $('auto-call').checked = s.automation === 'auto_call';
  $('auto-queue').checked = s.automation === 'auto_queue';
  // "Mode Now", there while mode switching is on.
  $('mode-now').hidden = !s.mode_switch.enabled || s.hound;
  renderHound();
  renderOthers();
  setupWaterfall();
  renderMode();
  renderUaham();
  renderQrz();
}

function renderMode() {
  const band = view.frequencies.find((f) => Math.abs(f.hz - view.settings.dial_hz) < 500000);
  $('st-mode').textContent = `${view.settings.mode}${band ? '  ' + band.band : ''}`;
}

function renderListening() {
  $('monitor').classList.toggle('on', view.listening === 'sound_card');
  renderTx();
}

function renderTx() {
  const st = $('st-tx');
  const tx = view.transmitting;
  const tune = view.tuning;
  if (tx || tune) {
    // "Tx: TUNE" while tuning.
    const text = tx ? tx.text : 'TUNE';
    const simulated = tx ? tx.simulated : tune.simulated;
    st.textContent = t('tx_status', text) + (simulated ? ' ' + t('simulated') : '');
    st.className = 'indicator transmitting';
  } else if (view.qso && view.qso.watchdog_tripped) {
    st.textContent = t('runaway');
    st.className = 'indicator runaway';
  } else {
    const key = { sound_card: 'receiving', recordings: 'playback' }[view.listening] || 'monitor_off';
    st.textContent = t(key);
    st.className = 'indicator' + (view.listening === 'off' ? '' : ' receiving');
  }
  $('period-bar').classList.toggle('tx', !!tx);
  renderTxHeld();
}

// What went out last, beside what goes out now, as the window's status bar has it.
let lastTx = null;
function renderLastTx() {
  const st = $('st-last');
  st.hidden = !lastTx;
  if (lastTx) st.textContent = st.title = t('last_tx', lastTx);
}

// "Tx" and "Hold Tx Freq" are disabled while a transmission or Tune goes out with split, unless
// the settings allow frequency changes then; the engine takes neither then.
function renderTxHeld() {
  const s = view.settings;
  const onAir = [view.transmitting, view.tuning].some((on) => on && !on.simulated);
  const held = onAir && s.rig.kind !== 'none' && s.rig.split !== 'none' && !s.tx_qsy_allowed;
  $('tx-hz').disabled = held;
  $('free-freq').disabled = held || s.hound;
  $('free-freq').classList.toggle('on', s.free_freq.follow);
  $('hold-tx').disabled = held || s.hound;
}

// The "Tune" button says the Tune watchdog's seconds while tuning.
function renderTune() {
  const b = $('tune');
  const tune = view.tuning;
  b.classList.toggle('on', !!tune);
  b.textContent = tune && tune.left_s != null ? t('seconds_left', tune.left_s) : t('tune');
}

// "Decode": lit while the decoder is busy, and not to be pressed then.
function renderDecoding() {
  const b = $('decode');
  b.classList.toggle('on', !!view.decoding);
  b.disabled = !!view.decoding;
}

// "Pwr": the transmit level of the settings, as tall as the panel lets it, with a scale in dB
// beside it and the level under it as well as in its tip.
function renderPwr() {
  const pwr = $('pwr');
  pwr.value = view.settings.audio.tx_level_db;
  showPwr();
}

// The level "Pwr" shows: of the settings, or where a drag has it.
function showPwr() {
  const pwr = $('pwr');
  const db = Number(pwr.value).toFixed(1);
  pwr.title = t('pwr_tip', db);
  $('pwr-value').textContent = `${db} ${t('db')}`;
  drawPwrScale();
}

// A tick every 5 dB and a number every 10, beside where the slider's thumb stands for them: its
// track less the thumb's radius at either end.
function drawPwrScale() {
  const c = $('pwr-scale');
  const w = c.clientWidth, h = c.clientHeight;
  if (!w || !h) return;
  const ctx = canvasOf(c, w, h);
  const thumb = 8;
  const top = thumb, bottom = $('pwr').clientHeight - thumb;
  ctx.strokeStyle = ctx.fillStyle = css('--dim');
  ctx.lineWidth = 1;
  ctx.font = '9px system-ui, sans-serif';
  ctx.textAlign = 'right';
  ctx.textBaseline = 'middle';
  ctx.beginPath();
  for (let level = 0; level <= 60; level += 5) {
    const y = Math.round(top + (bottom - top) * level / 60) + 0.5;
    const major = level % 10 === 0;
    ctx.moveTo(w - (major ? 5 : 3), y);
    ctx.lineTo(w, y);
    if (major) ctx.fillText(level ? `-${level}` : '0', w - 6, y);
  }
  ctx.stroke();
}

// A canvas of `w` by `h` CSS pixels, sharp at the screen's density, cleared.
function canvasOf(c, w, h) {
  const dpr = window.devicePixelRatio || 1;
  if (c.width !== Math.round(w * dpr) || c.height !== Math.round(h * dpr)) {
    c.width = Math.round(w * dpr);
    c.height = Math.round(h * dpr);
  }
  const ctx = c.getContext('2d');
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);
  return ctx;
}

// The input level, as the window shows it too: the highest sample of a reading in dB of the
// 16-bit samples, its dBFS + 90.3, on a scale of 0 to "90+". A column of segments, 2 dB each (3
// where it is short), as tall as the panel lets it, with a tick every 5 dB and a number every 10.
// A segment is lit in its zone's colour: amber under 30 dB, too quiet; green to 80; yellow to 89,
// close to full scale; red over. The highest of the last 0.8 s stays lit in white. The reading
// beside it in its zone's colour, clipping in red under it.
const FULL_SCALE_DB = 90.3;
let levelSeen = []; // [ms, dB] of the last 0.8 s

// A zone's colour of a meter, written as text on the panel: towards black by the look's
// --zone-dark, as the bright zones do not read on a light panel (the window's `zone_text`).
function zoneText(colour) {
  const f = Number(css('--zone-dark')) || 0;
  const c = [1, 3, 5].map((i) => parseInt(colour.slice(i, i + 2), 16));
  return rgb(c.map((x) => Math.round(x * (1 - f))));
}

function levelColour(db) {
  if (db < 30) return '#ffb400';
  if (db < 80) return '#3fd46b';
  if (db < 89) return '#ffe03d';
  return '#ff4a3d';
}

function renderLevel() {
  const c = $('level-meter');
  const w = c.clientWidth, h = c.clientHeight;
  if (!w || !h) return;
  const ctx = canvasOf(c, w, h);
  const bar = { left: 2, width: 12, top: 5, height: h - 10 };
  const bottom = bar.top + bar.height;
  const y = (db) => bottom - bar.height * Math.min(1, Math.max(0, db / 90));
  const x = bar.left + bar.width + 3;
  ctx.strokeStyle = ctx.fillStyle = css('--dim');
  ctx.lineWidth = 1;
  ctx.font = '10px system-ui, sans-serif';
  ctx.textBaseline = 'middle';
  ctx.beginPath();
  ctx.moveTo(x + 0.5, bar.top);
  ctx.lineTo(x + 0.5, bottom);
  // A number every 10 dB, or every 20 where they would touch; "90+" at the top.
  const every = bar.height / 9 < 11 ? 20 : 10;
  for (let db = 0; db <= 90; db += 5) {
    const at = Math.round(y(db)) + 0.5;
    ctx.moveTo(x, at);
    ctx.lineTo(x + (db % 10 === 0 ? 5 : 3), at);
    if (db === 90 || (db % every === 0 && db + every <= 90)) ctx.fillText(db === 90 ? '90+' : String(db), x + 7, at);
  }
  ctx.stroke();
  const l = view && view.level;
  const text = $('level-text');
  const clip = $('level-clip');
  let db = null, peak = null;
  if (l) {
    db = l.peak_db + FULL_SCALE_DB;
    const now = performance.now();
    levelSeen.push([now, db]);
    levelSeen = levelSeen.filter(([at]) => now - at <= 800);
    peak = Math.max(...levelSeen.map(([, v]) => v));
  } else {
    levelSeen = [];
  }
  const step = bar.height / 45 >= 3 ? 2 : 3;
  const segments = Math.round(90 / step);
  const pitch = bar.height / segments;
  const gap = pitch >= 4 ? 1 : 0.5;
  const place = (v) => Math.min(segments, Math.max(0, Math.round(v / step)));
  const lit = db == null ? 0 : place(db);
  const held = peak == null || place(peak) <= lit ? -1 : place(peak) - 1;
  for (let i = 0; i < segments; i++) {
    const low = bottom - i * pitch;
    ctx.fillStyle = i < lit ? levelColour((i + 0.5) * step) : i === held ? css('--text') : css('--unlit');
    ctx.fillRect(bar.left, low - pitch + gap, bar.width, pitch - gap);
  }
  text.textContent = db == null ? '—' : `${Math.round(db)} ${t('db')}`;
  text.style.color = db == null ? '' : zoneText(levelColour(db));
  const clipped = !!l && l.clipped > 0;
  clip.hidden = !clipped;
  clip.textContent = clipped ? t('clipping', (l.clipped * 100).toFixed(2)) : '';
}

function renderRig() {
  const st = $('st-rig');
  const r = view.rig;
  st.classList.remove('error');
  if (view.settings.rig.kind === 'none') {
    st.textContent = t('rig_none_status');
    // With no CAT, DTR or RTS may still key PTT through Hamlib: what went wrong with it.
    if (r.error && ['dtr', 'rts'].includes(view.settings.rig.ptt)) {
      st.textContent += ': ' + r.error;
      st.classList.add('error');
    }
  } else if (r.connected) {
    // "S" by the dial while the transceiver transmits with split; and what it refused last.
    st.textContent = t('rig_connected', (r.dial_hz / 1e6).toFixed(6)) + (r.split ? '  S' : '') + (r.ptt ? '  PTT' : '');
    if (r.error) {
      st.textContent += ': ' + r.error;
      st.classList.add('error');
    }
  } else {
    st.textContent = t('rig_off') + (r.error ? ': ' + r.error : '');
    st.classList.add('error');
  }
}

// The transceiver's meters as its own panel shows them, under the reports as in the window: a bar
// of segments each, its scale under it and the reading beside it, lit while it transmits. Only the
// meters it reads, which the engine lists.
const METERS = {
  power: { name: 'meter_power', tip: 'meter_power_tip', scale: [[0, '0'], [0.5, '50'], [1, '100%']] },
  swr: { name: 'meter_swr', tip: 'meter_swr_tip', scale: [[0, '1'], [0.2, '1.5'], [1 / 3, '2'], [0.5, '3'], [1, '∞']] },
  alc: { name: 'meter_alc', tip: 'meter_alc_tip', scale: [[0, '0'], [0.5, '0.5'], [1, '1']] },
};
const SEGMENTS = 20;

// Where a reading stands on its meter, 0 to 1. SWR's is the reflection coefficient, as a
// transceiver's scale has it: 1.5 a fifth of the way, 2 a third, 3 half, infinity the end.
function meterPlace(kind, value) {
  const v = Number.isNaN(value) ? 0 : value;
  const place = kind === 'swr' ? 1 - 2 / (Math.max(v, 1) + 1) : v;
  return Math.min(1, Math.max(0, place));
}

// The colour of a meter at a place on it: SWR's green to 1.5, yellow to 2 and red over it; ALC's
// red over half its scale.
function meterColour(kind, place) {
  if (kind === 'swr') {
    if (place <= meterPlace('swr', 1.5)) return '#3fd46b';
    return place <= meterPlace('swr', 2) ? '#ffe03d' : '#ff4a3d';
  }
  return kind === 'alc' && place > 0.5 ? '#ff4a3d' : '#ffb400';
}

// A reading as its meter says it; none for an SWR under 1, which is no reading.
function meterText(kind, v) {
  if (kind === 'power') return `${(v * 100).toFixed(0)}%`;
  if (kind === 'swr') {
    if (Number.isNaN(v) || v < 1) return null;
    return v >= 10 ? v.toFixed(0) : v.toFixed(2);
  }
  return v.toFixed(2);
}

function meterRow(kind) {
  const row = document.createElement('div');
  row.className = 'meter';
  const bar = document.createElement('div');
  bar.className = 'bar';
  bar.setAttribute('aria-hidden', 'true');
  for (let i = 0; i < SEGMENTS; i++) bar.append(document.createElement('span'));
  const scale = document.createElement('div');
  scale.className = 'scale';
  scale.setAttribute('aria-hidden', 'true');
  for (const [at, text] of METERS[kind].scale) {
    const mark = cell(text, at <= 0 ? 'first' : at >= 1 ? 'last' : '');
    mark.style.left = `${at * 100}%`;
    scale.append(mark);
  }
  row.append(cell('', 'name'), bar, cell('', 'value'), scale);
  return row;
}

let meterKinds = null; // the meters the panel has rows for
function renderMeters() {
  const box = $('meters');
  const meters = (view.rig && view.rig.meters) || [];
  box.hidden = meters.length === 0;
  const kinds = meters.map((m) => m.kind).join(' ');
  if (kinds !== meterKinds) {
    meterKinds = kinds;
    box.replaceChildren(...meters.map((m) => meterRow(m.kind)));
  }
  meters.forEach((m, i) => {
    const row = box.children[i];
    row.title = t(METERS[m.kind].tip);
    row.querySelector('.name').textContent = t(METERS[m.kind].name);
    const v = m.value;
    const reading = v == null ? null : meterText(m.kind, v);
    const lit = v == null ? 0 : Math.round(meterPlace(m.kind, v) * SEGMENTS);
    [...row.querySelector('.bar').children].forEach((s, j) => {
      s.style.background = j < lit ? meterColour(m.kind, (j + 0.5) / SEGMENTS) : '';
    });
    const value = row.querySelector('.value');
    value.textContent = reading ?? '—';
    value.classList.toggle('none', reading == null);
    value.style.color = m.kind === 'swr' && reading != null ? zoneText(meterColour('swr', meterPlace('swr', v))) : '';
  });
}

// The queue of a pile-up, the right block of tab "1", as the window shows it: the partner, those
// waiting in the order the automaton takes them (numbered), then the postponed, the logged and
// the gone. A double-click on a station, Enter on it, or "Next caller" for the first waiting,
// works it.
// Those the automaton answers in their turn: calling us, back, or gone to another and not called
// once yet.
const waits = (c) =>
  (c.standing === 'Calling' || c.standing === 'Back' || (c.standing === 'Gone' && !c.tried)) && !c.held;
const signed = (n) => (n < 0 ? '-' : '+') + String(Math.abs(n)).padStart(2, '0');

function renderCallers() {
  const callers = (view.qso && view.qso.callers) || [];
  const period = view.settings.mode === 'FT4' ? 7.5 : 15;
  let n = 0;
  $('callers').replaceChildren(...callers.map((c) => {
    const row = document.createElement('div');
    row.className = 'caller';
    row.setAttribute('role', 'listitem');
    row.tabIndex = 0;
    row.dataset.call = c.call;
    row.title = c.country ? `${c.country}\n${t('caller_tip')}` : t('caller_tip');
    const mark = c.standing === 'Working' ? '▶' : waits(c) ? String(++n) : '';
    row.append(
      cell(mark, 'mark'),
      cell('', c.flag ? `flag flag-${c.flag}` : ''),
      cell(c.held ? `${c.call} ?` : c.call, 'call'),
      cell(signed(c.snr), 'snr'),
      cell(standingText(c, period), 'state'),
    );
    return row;
  }));
  $('next-caller').disabled = !callers.some(waits);
  markQueue();
}

// What became of a station in the queue, as the queue says it.
function standingText(c, period) {
  const secs = Math.floor(c.periods * period);
  const state = {
    Calling: () => `${t('caller_calling')} ${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')}`,
    Working: () => `${t('caller_working')} ×${c.repeats}`,
    Postponed: () => t('caller_postponed'),
    Back: () => t(c.roger ? 'caller_back_roger' : 'caller_back'),
    Logged: () => t('caller_logged'),
    Gone: () => t(c.tried ? 'caller_gone_tried' : 'caller_gone'),
  }[c.standing];
  return state ? state() : '';
}

// The mark a line from a station in the queue carries after its message: what became of the
// station there, whichever line of its it is.
const STANDING_MARK = { Working: '▶', Calling: '•', Postponed: '⏸', Back: '↩', Logged: '✔', Gone: '↗' };

function markQueue(lines = document.querySelectorAll('.line[data-caller]')) {
  const callers = (view.qso && view.qso.callers) || [];
  const period = view.settings.mode === 'FT4' ? 7.5 : 15;
  for (const el of lines) {
    const c = callers.find((c) => c.call === el.dataset.caller);
    const mark = el.querySelector('.queue');
    mark.textContent = c ? STANDING_MARK[c.standing] || '' : '';
    mark.title = c ? `${t('callers')}: ${standingText(c, period)}` : '';
  }
}

// "CQ only", which says "CQ/73" when 73s count too ("Highlight also messages with 73 or RR73",
// "Treat 73's as CQ") and which a Hound does not have.
function renderCqOnly() {
  const s = view.settings;
  const name = s.highlighting.also_73 || s.treat_73 ? 'cq_73' : 'cq_only';
  $('cq-only-box').hidden = s.hound;
  $('cq-only-box').title = t(`${name}_tip`);
  $('cq-only-name').textContent = t(name);
  $('cq-only').checked = s.cq_only;
}

// The Hound: "H" red while on; "Rx All Freqs" and the red "Hound" by the frequencies; and the rest
// the Hound's: "Tx even/1st", "Auto CQ" and "Auto Call" off, "Hold Tx Freq" held, only Tx1 and
// Tx3 to pick.
function renderHound() {
  const s = view.settings;
  const hound = s.hound;
  $('hound').classList.toggle('on', hound);
  $('hound').setAttribute('aria-pressed', String(hound));
  $('rx-all-box').hidden = !hound;
  $('rx-all').checked = s.rx_all_freqs;
  $('hound-label').hidden = !hound;
  $('hold-tx').checked = s.hold_tx || hound;
  for (const id of ['hold-tx', 'tx-first', 'auto-cq', 'auto-call', 'auto-queue']) $(id).disabled = hound;
  renderTxHeld();
  txRows.forEach((row, i) => {
    const off = hound && i !== 0 && i !== 2;
    row.radio.disabled = off;
    row.now.disabled = off;
  });
}

// "WD:Nm": yellow in the last minute while transmitting is allowed, red when it has taken the
// permission. In its place "HWD:Nm" in a Hound's last two minutes of calling the Fox: yellow in
// the last one, red when it has taken the permission; "WD:1m" stands over "HWD:2m".
function renderWatchdog() {
  const st = $('st-wd');
  const q = view.qso;
  const n = q ? q.watchdog_minutes : null;
  const h = q ? q.hound_minutes : null;
  const hwd = h != null && h <= 2 && (h < 2 || n !== 1);
  st.hidden = n == null && !hwd;
  if (st.hidden) return;
  st.textContent = hwd ? t('hound_watchdog_label', h) : t('watchdog_label', n);
  st.classList.toggle('warn', hwd ? h === 1 : n === 1 && q.tx_enabled);
  st.classList.toggle('alarm', hwd ? h === 0 : q.watchdog_tripped);
}

// "MS n/N" while mode switching runs.
function renderModeSwitch() {
  const st = $('st-ms');
  const ms = view.qso ? view.qso.mode_switch : null;
  st.hidden = !ms;
  if (ms) st.textContent = t('mode_switch_label', ms[0], ms[1]);
}

function renderQso() {
  const q = view.qso;
  if (!q) return;
  renderWatchdog();
  renderModeSwitch();
  $('add-ignore').disabled = !q.partner;
  $('lookup-call3').disabled = !q.partner;
  $('add-call3').disabled = !q.partner;
  renderTx();
  $('enable-tx').classList.toggle('on', q.tx_enabled);
  $('tx-first').checked = q.tx_first;
  $('pounce').checked = q.pounce;
  const p = q.partner;
  setIfIdle($('dx-call'), p ? p.call : '');
  setIfIdle($('dx-grid'), p && p.grid ? p.grid : '');
  setIfIdle($('report'), q.report);
  $('reports').value = p ? t('sent_rcvd', p.rst_sent ?? '—', p.rst_rcvd ?? '—') : '';
  $('bearing').value = p && p.bearing ? t('bearing', p.bearing.azimuth, p.bearing.km) : '';
  q.messages.forEach((text, i) => {
    const row = txRows[i];
    setIfIdle(row.text, text);
    row.radio.checked = q.next === `Tx${i + 1}`;
  });
  txRows[4].text.classList.toggle('kept', !!q.keep_tx5);
  // Tx1 skipped (a double-click on it) is greyed, its box disabled.
  txRows[0].text.disabled = q.tx1_skipped === true;
  renderCallers();
}

// Tab "1", made once: a box being written in stays as the engine's word comes in.
const txRows = [];
function buildTxRows() {
  const grid = $('tx-grid');
  for (let i = 0; i < 6; i++) {
    const name = `Tx${i + 1}`;
    const text = document.createElement('input');
    text.className = 'tx-text';
    text.name = name;
    text.autocomplete = 'off';
    text.spellcheck = false;
    text.setAttribute('aria-label', name);
    // Tx5 is a box with "Tx Macros" to drop down beside it, as in the window (a `datalist` would
    // offer only those with what is in the box), and Enter adds what is in it.
    let cell = text;
    if (i === 4) {
      text.dataset.i18nTitle = 'free_text_tip';
      text.addEventListener('keydown', (e) => {
        if (e.key === 'Enter' && text.value.trim()) send({ add_macro: text.value });
      });
      const list = document.createElement('select');
      list.id = 'tx5-macros';
      list.dataset.i18nAria = 'tx5_macros';
      list.dataset.i18nTitle = 'free_text_tip';
      list.addEventListener('change', () => {
        if (list.value) send({ message: { tx: name, text: list.value } });
        list.selectedIndex = 0;
      });
      cell = document.createElement('div');
      cell.className = 'tx5';
      cell.append(text, list);
    }
    entry(text, () => (view.qso ? view.qso.messages[i] : ''), (value) => send({ message: { tx: name, text: value } }));
    const radio = document.createElement('input');
    radio.type = 'radio';
    radio.name = 'next';
    radio.value = name;
    // Double-clicks on Tx1, Tx4 and Tx5, on "Next" or "Now": Tx1 skipped or not, RR73 or RRR, the
    // standard 73 back. The first two are settings of the engine.
    const double = { 0: 'tx1_double_tip', 3: 'tx4_double_tip', 4: 'tx5_double_tip tx5_right_tip' }[i];
    radio.dataset.i18nTitle = double ? `send_next_tip ${double}` : 'send_next_tip';
    radio.addEventListener('change', () => send({ select: name }));
    const now = document.createElement('button');
    now.textContent = `Tx ${i + 1}`;
    now.dataset.i18nTitle = double ? `now_tip ${double}` : 'now_tip';
    now.addEventListener('click', () => send({ now: name }));
    const doubleClick = () => {
      const s = view.settings;
      // Not where Tx1 may not be skipped.
      if (i === 0) { if (view.qso?.tx1_skipped != null) send({ settings: { ...s, skip_tx1: !s.skip_tx1 } }); }
      else if (i === 3) send({ settings: { ...s, rr73: !s.rr73 } });
      // A kept text stays.
      else if (i === 4 && !view.qso?.keep_tx5) send({ message: { tx: name, text: '' } });
    };
    if (double) for (const el of [radio, now]) el.addEventListener('dblclick', doubleClick);
    // A right-click on Tx5 keeps its text for the next station, or lets it go.
    if (i === 4) {
      for (const el of [radio, now]) {
        el.addEventListener('contextmenu', (e) => {
          e.preventDefault();
          send({ keep_tx5: !view.qso?.keep_tx5 });
        });
      }
    }
    grid.append(cell, radio, now);
    txRows.push({ text, radio, now });
  }
}

// A box the operator types into: what is typed is set by Enter or by leaving the box, and Esc
// leaves it as it was.
function entry(input, current, set) {
  input.addEventListener('change', () => {
    if (input.value.trim() !== current()) set(input.value);
  });
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') input.blur();
    if (e.key === 'Escape') {
      input.value = current();
      input.blur();
    }
  });
}

// The tab "Ignore": the list, one callsign a line, as the engine keeps it.
function renderIgnored() {
  setIfIdle($('ignored'), (view.ignored || []).join('\n'));
}

// The tab "Others": mode switching and the priority of Auto Call.
function renderOthers() {
  const s = view.settings;
  const ms = s.mode_switch;
  $('auto-ignore').checked = s.ignore.auto;
  $('ms-enabled').checked = ms.enabled;
  $('ms-title').textContent = t(ms.smart ? 'smart_mode_switching' : 'mode_switching');
  setIfIdle($('ms-auto-call'), ms.auto_call);
  setIfIdle($('ms-auto-cq'), ms.auto_cq);
  $('ms-alternate').checked = ms.alternate;
  $('treat-73').checked = s.treat_73;
  for (const id of ['ms-auto-call', 'ms-auto-cq', 'ms-alternate']) $(id).disabled = !ms.enabled;
  $('priority').value = s.priority;
  renderFiltering();
  renderAlerts();
}

// The tab "Alerts": its boxes and "Custom Alerts".
function renderAlerts() {
  const a = view.settings.alerts;
  for (const group of document.querySelectorAll('#tab-alerts .news')) {
    for (const box of group.querySelectorAll('input')) box.checked = a[group.dataset.news][box.dataset.kind];
  }
  setIfIdle($('custom-alerts'), a.custom.join(','));
}

function sendAlerts() {
  const s = view.settings;
  const a = structuredClone(s.alerts);
  for (const group of document.querySelectorAll('#tab-alerts .news')) {
    for (const box of group.querySelectorAll('input')) a[group.dataset.news][box.dataset.kind] = box.checked;
  }
  a.custom = $('custom-alerts').value.split(/[\s,;]+/).filter(Boolean).map((x) => x.toUpperCase());
  send({ settings: { ...s, alerts: a } });
}

// The "Alerts log", the newest at the bottom.
function renderAlertLog() {
  const log = $('alerts-log');
  log.value = (view.alert_log || []).join('\n');
  log.scrollTop = log.scrollHeight;
}

// The engine's audio alerts are played by it on its computer. A page open on another one plays
// them there too, as tones of the hertz and milliseconds the engine gives (0 Hz a pause).
const LOOPBACK = location.hostname === 'localhost' || location.hostname === '[::1]' || location.hostname.startsWith('127.');
let sounds = null;
function playTones(tones) {
  if (LOOPBACK || !sounds) return;
  let at = sounds.currentTime + 0.05;
  for (const [hz, ms] of tones) {
    const length = ms / 1000;
    if (hz) {
      const tone = sounds.createOscillator();
      const gain = sounds.createGain();
      tone.frequency.value = hz;
      // Faded in and out over 5 ms, so that none clicks.
      gain.gain.setValueAtTime(0, at);
      gain.gain.linearRampToValueAtTime(0.25, at + 0.005);
      gain.gain.setValueAtTime(0.25, at + length - 0.005);
      gain.gain.linearRampToValueAtTime(0, at + length);
      tone.connect(gain).connect(sounds.destination);
      tone.start(at);
      tone.stop(at + length);
    }
    at += length;
  }
}

// The continents of "Ignore CQ DX from:" in this order, after a blank, which is off.
function fillCqDxFrom() {
  const select = $('cq-dx-from');
  const was = select.value;
  const names = t('continents');
  const options = [['', t('mode_off')]];
  for (const code of ['AF', 'NA', 'SA', 'OC', 'EU', 'AS', 'AN']) options.push([code, names[CONTINENTS.indexOf(code)]]);
  select.replaceChildren(...options.map(([value, name]) => new Option(name, value)));
  select.value = was;
}

// The filtering: "Filtering", its tabs "Filtering" and "Prefixes", "Min Signal".
function renderFiltering() {
  const f = view.settings.filtering;
  $('filtering').checked = f.enabled;
  $('filtering-box').classList.toggle('on', f.enabled);
  for (const group of document.querySelectorAll('#tab-filtering .news')) {
    for (const box of group.querySelectorAll('input')) box.checked = f[group.dataset.news][box.dataset.kind];
  }
  $('prefix-filter').value = f.prefixes;
  setIfIdle($('prefix-lines'), f.prefix_lines.join('\n'));
  $('cq-dx-from').value = f.cq_dx_from || '';
  $('cq-targets').value = f.cq_targets;
  setIfIdle($('cq-target-list'), f.cq_target_list.join(','));
  setIfIdle($('min-signal'), f.min_db);
}

function sendFiltering() {
  const s = view.settings;
  const f = structuredClone(s.filtering);
  f.enabled = $('filtering').checked;
  for (const group of document.querySelectorAll('#tab-filtering .news')) {
    for (const box of group.querySelectorAll('input')) f[group.dataset.news][box.dataset.kind] = box.checked;
  }
  f.prefixes = $('prefix-filter').value;
  f.prefix_lines = $('prefix-lines').value.split('\n').map((l) => l.trim()).filter(Boolean);
  f.cq_dx_from = $('cq-dx-from').value || null;
  f.cq_targets = $('cq-targets').value;
  f.cq_target_list = $('cq-target-list').value.split(/[\s,;]+/).filter(Boolean).map((x) => x.toUpperCase());
  const db = Math.round(Number($('min-signal').value));
  if (Number.isFinite(db)) f.min_db = Math.max(-30, Math.min(30, db));
  send({ settings: { ...s, filtering: f } });
}

function sendOthers() {
  const s = view.settings;
  const turn = (id, was) => {
    const n = Math.round(Number($(id).value));
    return Number.isFinite(n) ? Math.max(0, Math.min(999, n)) : was;
  };
  const mode_switch = {
    ...s.mode_switch,
    enabled: $('ms-enabled').checked,
    auto_call: turn('ms-auto-call', s.mode_switch.auto_call),
    auto_cq: turn('ms-auto-cq', s.mode_switch.auto_cq),
    alternate: $('ms-alternate').checked,
  };
  send({ settings: { ...s, mode_switch, treat_73: $('treat-73').checked, priority: $('priority').value } });
}

// The continents of the country filter, by the two letters the settings keep them by.
const CONTINENTS = ['AF', 'AN', 'AS', 'EU', 'NA', 'OC', 'SA'];

// A button a continent in `box`; `toggle` is told the continent of the one pressed.
function continentButtons(box, toggle) {
  for (const code of CONTINENTS) {
    const b = document.createElement('button');
    b.type = 'button';
    b.addEventListener('click', () => toggle(code));
    box.append(b);
  }
}

// The buttons as the filter has them: by name, or by the two letters with the name for a tooltip.
function renderContinents(box, chosen, byName) {
  [...box.children].forEach((b, i) => {
    const name = t('continents')[i];
    b.textContent = byName ? name : CONTINENTS[i];
    b.title = byName ? '' : name;
    b.setAttribute('aria-pressed', chosen.includes(CONTINENTS[i]));
  });
}

const toggled = (list, item) => (list.includes(item) ? list.filter((x) => x !== item) : [...list, item]);

// One click on the "UaHam" tab changes the country filter at once.
function setFilter(change) {
  const filter = structuredClone(view.settings.filter);
  change(filter);
  send({ settings: { ...view.settings, filter } });
}

// What the country filter does now, for the status bar: "hunt 12, excluding 4, EU".
function filterDoes(f) {
  const hunting = f.hunt ? f.wanted.length : 0;
  const excluding = f.exclude ? f.excluded.length : 0;
  const parts = [
    hunting && t('status_hunting', hunting),
    excluding && t('status_excluding', excluding),
    f.continents.join(' '),
  ];
  return parts.filter(Boolean).join(', ');
}

function renderUaham() {
  const s = view.settings;
  $('filter-exclude').checked = s.filter.exclude;
  $('filter-exclude-text').textContent = t('quick_exclude', s.filter.excluded.length);
  $('filter-hunt').checked = s.filter.hunt;
  $('filter-hunt-text').textContent = t('quick_hunt', s.filter.wanted.length);
  renderContinents($('filter-continents'), s.filter.continents, false);
  $('uaham-hidden').textContent = String(view.hidden);
  const site = view.site;
  let state;
  if (!site.enabled) state = t('off');
  else if (site.error) state = t('site_error', site.error);
  else if (site.clients > 0) state = t('connected_on_port', site.port);
  else state = t('waiting_on_port', site.port ?? '—');
  $('uaham-site').textContent = state;
  $('uaham-sent').textContent = String(site.sent);

  const filter = $('st-filter');
  const does = filterDoes(s.filter);
  filter.hidden = !does;
  filter.textContent = t('filter_status', does, view.hidden);
  const st = $('st-site');
  st.hidden = !site.enabled;
  st.textContent = (site.clients > 0 ? t('site_connected', site.sent) : t('site_waiting', site.port ?? '—'))
    + (site.unsent ? t('site_unsent', site.unsent) : '');
  // As the window has it: red with an error, yellow while QSOs wait to be sent.
  st.classList.toggle('error', !!site.error);
  st.classList.toggle('warning', !site.error && site.unsent > 0);
}

// The program's time, ms since 1970: this machine's clock, and what the engine keeps ahead of
// it when time servers keep its time (`Settings::clock`).
function nowMs() {
  return Date.now() + ((view && view.clock && view.clock.offset_ms) || 0);
}

// The program's clock as the window's status bar says it: its offset from the computer's, and
// whether the time servers answered; the same words under its settings.
function renderClock() {
  const c = view.clock || { sync: false, offset_ms: 0 };
  const offset = (c.offset_ms >= 0 ? '+' : '') + (c.offset_ms / 1000).toFixed(3);
  let text, tip, level = '';
  if (c.server) {
    text = t('clock_label', offset);
    tip = t('clock_tip', c.server, offset) + (c.error ? '\n' + c.error : '');
    if (c.error) level = 'warning';
  } else if (c.error) {
    [text, tip, level] = [t('clock_no_server'), c.error, 'error'];
  } else {
    [text, tip] = [t('clock_asking'), t('clock_sync_tip')];
  }
  for (const el of [$('st-clock'), $('set-clock-state')]) {
    el.hidden = !c.sync;
    el.textContent = text;
    el.title = tip;
    el.classList.toggle('error', level === 'error');
    el.classList.toggle('warning', level === 'warning');
  }
}

// The program's own tab "Heard by": who hears this station, the last half hour, the partner of
// the QSO standing out, as in the window.
function hhmmOf(s, seconds) {
  const d = ((s % 86400) + 86400) % 86400;
  const two = (n) => String(n).padStart(2, '0');
  const text = `${two(Math.floor(d / 3600))}:${two(Math.floor(d / 60) % 60)}`;
  return seconds ? `${text}:${two(d % 60)}` : text;
}

function renderHeardBy() {
  if (!view) return;
  const h = view.heard_by || { stations: [] };
  $('heard-by-ask').checked = !!view.settings.psk_reporter.heard_by;
  const asked = $('heard-by-asked');
  asked.textContent = h.error || (h.asked_s != null ? t('heard_by_asked', hhmmOf(h.asked_s)) : '');
  asked.classList.toggle('warning', !!h.error);
  const summary = $('heard-by-summary');
  const box = $('heard-by');
  // How they hear this station against how it hears them, a warning when they hear it weakly.
  const b = h.balance;
  const balance = $('heard-by-balance');
  let said = '';
  if (b) said = b.weak ? t('heard_weak', Math.abs(b.db), b.stations) : t('heard_balance', signed(b.db), b.stations);
  balance.textContent = said;
  balance.classList.toggle('warning', !!b && b.weak);
  if (!h.stations.length) {
    summary.textContent = t('heard_by_none');
    summary.classList.add('dim');
    box.replaceChildren();
    return;
  }
  summary.classList.remove('dim');
  let text = t('heard_by_summary', h.stations.length, h.countries);
  if (h.farthest) text += t('heard_by_farthest', h.farthest[0], h.farthest[1]);
  summary.textContent = text;
  const partner = view.qso && view.qso.partner && view.qso.partner.call;
  const [utc, call, country, grid, km, db, band, tx, via] = t('heard_by_columns').split('|');
  const head = [utc, '', call, country, grid, km, db, band, tx, via].map((name) => cell(name, 'head'));
  const rows = h.stations.flatMap((s) => {
    const name = cell(s.call, s.call === partner ? 'call partner' : 'call');
    const source = s.via === 'air' ? t('heard_by_air') : 'PSK Reporter';
    return [
      cell(hhmmOf(s.time_s, true)),
      cell('', s.flag ? `flag flag-${s.flag}` : ''),
      name,
      cell(s.country || ''),
      cell(s.grid),
      cell(s.km != null ? String(s.km) : '', 'num'),
      cell(s.snr != null ? signed(s.snr) : '', 'num'),
      cell(s.band),
      cell(s.tx_hz != null ? String(s.tx_hz) : '', 'num'),
      cell(s.reports > 1 ? `${source} ×${s.reports}` : source, 'dim'),
    ];
  });
  box.replaceChildren(...head, ...rows);
}

function renderQrz() {
  const box = $('qrz');
  box.replaceChildren();
  const a = view.qrz;
  if (!view.settings.qrz_user) {
    box.append(cell(t('add_qrz')));
    return;
  }
  if (!a) return;
  if (a.failed) {
    box.append(cell(t('qrz_failed', `${a.failed.call}: ${a.failed.reason}`)));
    return;
  }
  const r = a.found;
  const line = (...parts) => {
    const text = parts.filter(Boolean).join(', ');
    if (text) box.append(cell(text), document.createElement('br'));
  };
  box.append(cell(r.call, 'call'), document.createElement('br'));
  line(r.name);
  line(r.address, r.town, r.state, r.postcode);
  line(r.country, r.grid);
  line(r.email);
  const link = document.createElement('a');
  link.href = 'https://www.qrz.com/db/' + encodeURIComponent(r.call);
  link.target = '_blank';
  link.rel = 'noopener noreferrer';
  link.textContent = t('open_qrz');
  box.append(link);
}

// ---------------------------------------------------------------- dialogs

function fillDevices() {
  const d = view.devices;
  for (const [id, list, path] of [['audio-input', d && d.inputs, 'input'], ['audio-output', d && d.outputs, 'output']]) {
    const sel = $(id);
    const chosen = view.settings.audio[path] ?? '';
    sel.replaceChildren(new Option(t('system_default'), ''));
    for (const dev of list || []) sel.add(new Option(dev.name + (dev.default ? ' *' : ''), dev.id));
    if (chosen && ![...sel.options].some((o) => o.value === chosen)) sel.add(new Option(chosen, chosen));
    sel.value = chosen;
  }
}

const getPath = (obj, path) => path.split('.').reduce((o, k) => (o == null ? o : o[k]), obj);
function setPath(obj, path, value) {
  const keys = path.split('.');
  const last = keys.pop();
  keys.reduce((o, k) => o[k], obj)[last] = value;
}

// ---------------------------------------------------------------- the settings' "Radio"

// The name of rigctld among Hamlib's transceivers.
const NET_RIGCTL = 'Hamlib NET rigctl';
// The names of OmniRig's rigs.
const OMNIRIG = [['omni_rig1', 'OmniRig Rig 1'], ['omni_rig2', 'OmniRig Rig 2']];
// "Test CAT": the transceiver settings the engine runs with until the dialog closes.
let testing = null;

const rigValue = (r) => (r.kind === 'hamlib' ? 'hamlib:' + r.model : r.kind);
const rigName = (r) => OMNIRIG.find(([kind]) => kind === r.kind)?.[1] || r.model_name || 'Hamlib #' + r.model;

// "Rig:": "None", then Hamlib's transceivers by name, "Hamlib NET rigctl" among them,
// and OmniRig's rigs where the engine has OmniRig. Without the library, the one chosen is still
// named. And the serial ports there are.
function fillRigs(chosen = $('rig-model').value, name = $('rig-model').selectedOptions[0]?.text) {
  const sel = $('rig-model');
  const entries = (view.rigs?.models || []).map((m) => ['hamlib:' + m.model, m.name]);
  entries.push(['rigctld', NET_RIGCTL]);
  if (view.rigs?.omnirig) entries.push(...OMNIRIG);
  const key = (e) => e[1].toLowerCase();
  entries.sort((a, b) => (key(a) < key(b) ? -1 : key(a) > key(b) ? 1 : 0));
  sel.replaceChildren(new Option(t('rig_none'), 'none'), ...entries.map(([v, n]) => new Option(n, v)));
  if (chosen && ![...sel.options].some((o) => o.value === chosen)) sel.add(new Option(name, chosen));
  sel.value = chosen || 'none';
  $('serial-ports').replaceChildren(...(view.rigs?.serial_ports || []).map((p) => new Option(p)));
}

// What "Rig:" and "Poll Interval:" give the settings.
function readRig(rig) {
  const v = $('rig-model').value;
  if (v.startsWith('hamlib:')) {
    rig.kind = 'hamlib';
    rig.model = Number(v.slice(7));
    rig.model_name = $('rig-model').selectedOptions[0].text;
  } else rig.kind = v;
  // From a tenth of a second, as OmniRig polls, to 99 seconds, by tenths.
  const seconds = Math.min(99, Math.max(0.1, Number($('poll-interval').value) || 1));
  rig.poll_ms = Math.round(seconds * 10) * 100;
}

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

// What can be changed with which transceiver, and how "Test CAT" and "Test PTT" stand.
function renderRadio() {
  if (!$('settings-dialog').open) return;
  const form = $('settings-form');
  const one = (path, value) => form.querySelector(`[data-path="${path}"]${value ? `[value="${value}"]` : ''}`);
  const all = (path) => form.querySelectorAll(`[data-path="${path}"]`);
  const checked = (path) => form.querySelector(`[data-path="${path}"]:checked`)?.value;
  const v = $('rig-model').value;
  const kind = v.startsWith('hamlib:') ? 'hamlib' : v;
  const model = view.rigs?.models.find((m) => 'hamlib:' + m.model === v);
  // What a model Hamlib was not asked about can do is not known: everything is offered.
  const omnirig = OMNIRIG.some(([k]) => k === kind);
  // OmniRig's rigs: COM is no port to give, and OmniRig's own settings choose the input.
  const [port, catPtt, micData] =
    kind === 'none' ? ['none', false, false]
      : kind === 'rigctld' ? ['network', true, true]
        : omnirig ? ['none', true, false]
          : model ? [model.port, model.cat_ptt, model.mic_data] : ['serial', true, true];
  const shown = kind === 'rigctld' ? 'rigctld' : ['network', 'usb'].includes(port) ? port : 'serial';
  for (const l of form.querySelectorAll('.cat-port')) l.hidden = l.dataset.port !== shown;
  const cat = kind !== 'none';
  for (const el of $('cat-control').querySelectorAll('input, select')) el.disabled = port === 'none';
  $('cat-control').classList.toggle('off', port === 'none');
  const serial = kind === 'hamlib' && port === 'serial';
  $('serial-parameters').classList.toggle('off', !serial);
  if (!catPtt && checked('rig.ptt') === 'cat') one('rig.ptt', 'vox').checked = true;
  one('rig.ptt', 'cat').disabled = !catPtt;
  const ptt = checked('rig.ptt');
  const pttPort = $('ptt-port').value.trim();
  const onCatPort = serial && (!pttPort || pttPort === one('rig.serial_port').value.trim());
  const hardware = checked('rig.serial.handshake') === 'hardware';
  // Not on the CAT port with its RTS taken by hardware handshake.
  one('rig.ptt', 'rts').disabled = onCatPort && hardware;
  const serialPtt = ptt === 'dtr' || ptt === 'rts';
  $('ptt-port').disabled = !serialPtt;
  $('ptt-port').placeholder = kind === 'hamlib' || omnirig ? t('the_cat_port') : '';
  for (const el of $('serial-parameters').querySelectorAll('input, select')) el.disabled = !serial;
  // The force of a control line PTT keys on the CAT port is the PTT's, and RTS is the port's own
  // with hardware handshake.
  if (serial) {
    one('rig.serial.dtr').disabled = onCatPort && ptt === 'dtr';
    one('rig.serial.rts').disabled = (onCatPort && ptt === 'rts') || hardware;
  }
  const source = cat && ptt === 'cat' && micData;
  for (const el of all('rig.audio_source')) el.disabled = !source;
  all('rig.audio_source')[0].closest('.group').classList.toggle('off', !source);
  for (const el of all('rig.split')) el.disabled = !cat;
  all('rig.split')[0].closest('.group').classList.toggle('off', !cat);
  // "Rig Data": the meters through Hamlib, the library or rigctld; and "Halt Tx when SWR > 2.5"
  // only while they are read.
  const meters = kind === 'hamlib' || kind === 'rigctld';
  $('rig-meters').disabled = !meters;
  $('halt-swr').disabled = !meters || !$('rig-meters').checked;
  $('rig-data').classList.toggle('off', !meters);

  const rig = formSettings().rig;
  const tested = testing !== null && same(testing, rig);
  const st = view.rig;
  $('test-cat').disabled = !cat;
  $('test-cat').classList.toggle('ok', tested && st.connected);
  $('test-cat').classList.toggle('failed', tested && !st.connected && !!st.error);
  // With no CAT, DTR and RTS are keyed at once; otherwise once CAT answers.
  $('test-ptt').disabled = !(kind === 'none' ? serialPtt : tested && st.connected && (serialPtt || ptt === 'cat'));
  $('test-ptt').setAttribute('aria-pressed', tested && st.ptt);
  // The transceiver's error while it is tested.
  $('test-error').textContent = (tested && st.error) || '';
  $('hamlib-path').placeholder = view.rigs?.library || '';
  const status = $('hamlib-status');
  const error = view.rigs?.hamlib_error;
  const missing = view.rigs?.omnirig ? 'hamlib_missing_omnirig' : 'hamlib_missing';
  status.textContent = !view.rigs ? '' : error ? t(missing, error) : view.rigs.hamlib;
  status.classList.toggle('warning', !!error);
  // "Update Hamlib", where the engine offers it: one update at a time, and none over another in
  // use.
  const update = view.rigs?.update;
  const inUse = update?.backed_up != null;
  $('hamlib-update').hidden = !update;
  $('hamlib-backed-up').hidden = !inUse;
  $('hamlib-said-row').hidden = !update?.error && !update?.restart;
  if (!update) return;
  $('update-hamlib').disabled = update.downloading || inUse;
  $('update-hamlib').title = t('update_hamlib_tip', update.version);
  $('revert-hamlib').disabled = update.downloading || !inUse;
  $('hamlib-downloading').hidden = !update.downloading;
  $('hamlib-replaced').textContent = update.backed_up || t('backed_up_none');
  const said = $('hamlib-said');
  said.textContent = update.error || (update.restart ? t('after_restart') : '');
  said.classList.toggle('error', !!update.error);
  said.classList.toggle('warning', !update.error);
}

function testCat(rig) {
  testing = rig;
  send({ test_cat: rig });
}

// The group "Special operating activity": its box is the Hound, the one activity in it.
function renderSpecialOp() {
  const on = $('special-op').checked;
  $('special-hound').checked = on;
  $('special-hound').disabled = !on;
}

// The time servers are asked only while the program keeps its time by them.
function renderClockSync() {
  $('set-clock-servers').disabled = !$('set-clock-sync').checked;
}

// ---------------------------------------------------------------- the settings' "Colors"

let defaults = null; // "Default 1" and "Default 2", from the server
let items = null;    // the list as the settings dialog has it, until "OK"
let menuItem = null; // the line whose menu is open
let picking = null;  // which of its colours is being chosen: 'foreground' or 'background'
let dragFrom = null; // the line being dragged

async function loadDefaults() {
  try {
    defaults = await (await fetch('/highlighting.json')).json();
  } catch {
    setTimeout(loadDefaults, 2000);
  }
}

const hex = (c) => '#' + c.map((x) => x.toString(16).padStart(2, '0')).join('');
const fromHex = (s) => [1, 3, 5].map((i) => parseInt(s.slice(i, i + 2), 16));

// An item as the list writes it: its name, and which of its colours are unset.
function itemText(item) {
  const unset = [];
  if (!item.foreground) unset.push(t('fg_unset'));
  if (!item.background) unset.push(t('bg_unset'));
  const name = t('kind_' + item.kind);
  return unset.length ? `${name} [${unset.join(' ')}]` : name;
}

// Move the item at `from` to stand before the one at `to` (`to` the length: last).
function moveItem(from, to) {
  const [item] = items.splice(from, 1);
  items.splice(to > from ? to - 1 : to, 0, item);
}

function renderHighlighting() {
  $('highlighting').replaceChildren(...items.map((item, i) => {
    const li = document.createElement('li');
    li.draggable = true;
    li.dataset.index = i;
    const box = document.createElement('input');
    box.type = 'checkbox';
    box.checked = item.enabled;
    box.addEventListener('change', () => { item.enabled = box.checked; });
    const name = cell(itemText(item), 'name');
    if (item.background) name.style.backgroundColor = rgb(item.background);
    const fg = ink(item.foreground, item.background);
    if (fg) name.style.color = rgb(fg);
    const label = document.createElement('label');
    label.append(box, name);
    li.append(label);
    return li;
  }));
}

function openItemMenu(x, y, i) {
  const menu = $('item-menu');
  menuItem = i;
  menu.hidden = false;
  const w = menu.offsetWidth, h = menu.offsetHeight;
  menu.style.left = Math.min(x, window.innerWidth - w - 4) + 'px';
  menu.style.top = Math.min(y, window.innerHeight - h - 4) + 'px';
  menu.querySelector('button').focus();
}

function closeItemMenu() {
  $('item-menu').hidden = true;
}

// "Tx Macros" as the settings dialog has them, until "OK": the texts, those picked, and the one
// being dragged.
let macros = { list: [], picked: new Set(), from: null };

function renderMacros() {
  $('macros-list').replaceChildren(...macros.list.map((text, i) => {
    const li = document.createElement('li');
    li.role = 'option';
    li.draggable = true;
    li.dataset.index = i;
    li.textContent = text;
    li.setAttribute('aria-selected', String(macros.picked.has(i)));
    return li;
  }));
  $('delete-macro').disabled = macros.picked.size === 0;
}

// "Add" (or Enter) puts the text at the bottom, in upper case and once; "Delete" takes those
// picked; a click picks one, Ctrl with it more; dragged, a macro moves.
function wireMacros() {
  const list = $('macros-list');
  const addMacro = () => {
    const text = $('new-macro').value.trim().toUpperCase();
    if (text && !macros.list.includes(text)) macros.list.push(text);
    $('new-macro').value = '';
    renderMacros();
  };
  $('add-macro').addEventListener('click', addMacro);
  $('new-macro').addEventListener('keydown', (e) => {
    if (e.key === 'Enter') { e.preventDefault(); addMacro(); }
  });
  $('delete-macro').addEventListener('click', () => {
    macros.list = macros.list.filter((_, i) => !macros.picked.has(i));
    macros.picked.clear();
    renderMacros();
  });
  list.addEventListener('click', (e) => {
    const li = e.target.closest('li');
    if (!li) return;
    const i = Number(li.dataset.index);
    if (e.ctrlKey || e.metaKey) {
      if (!macros.picked.delete(i)) macros.picked.add(i);
    } else {
      macros.picked = new Set([i]);
    }
    renderMacros();
  });
  // Up and Down pick the one above or below.
  list.addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
    e.preventDefault();
    const now = Math.max(-1, ...macros.picked);
    const next = Math.min(macros.list.length - 1, Math.max(0, now + (e.key === 'ArrowUp' ? -1 : 1)));
    if (macros.list.length) macros.picked = new Set([next]);
    renderMacros();
  });
  const unmark = () => { for (const li of list.children) li.classList.remove('above', 'below'); };
  list.addEventListener('dragstart', (e) => {
    const li = e.target.closest('li');
    macros.from = Number(li.dataset.index);
    e.dataTransfer.effectAllowed = 'move';
    e.dataTransfer.setData('text/plain', li.textContent);
  });
  list.addEventListener('dragover', (e) => {
    const li = e.target.closest('li');
    if (macros.from == null || !li) return;
    e.preventDefault();
    const above = dropAt(li, e) === Number(li.dataset.index);
    unmark();
    li.classList.add(above ? 'above' : 'below');
  });
  list.addEventListener('drop', (e) => {
    const li = e.target.closest('li');
    if (macros.from == null || !li) return;
    e.preventDefault();
    const from = macros.from;
    const to = dropAt(li, e);
    const [text] = macros.list.splice(from, 1);
    const at = to > from ? to - 1 : to;
    macros.list.splice(at, 0, text);
    macros.picked = new Set([at]);
    macros.from = null;
    renderMacros();
  });
  list.addEventListener('dragend', () => { macros.from = null; unmark(); });
}

// Where a line dragged over `li` would go: before it in its upper half, after it in its lower.
function dropAt(li, e) {
  const r = li.getBoundingClientRect();
  const i = Number(li.dataset.index);
  return e.clientY < r.top + r.height / 2 ? i : i + 1;
}

function wireHighlighting() {
  const list = $('highlighting');
  list.addEventListener('contextmenu', (e) => {
    const li = e.target.closest('li');
    if (!li) return;
    e.preventDefault();
    openItemMenu(e.clientX, e.clientY, Number(li.dataset.index));
  });
  const unmark = () => { for (const li of list.children) li.classList.remove('above', 'below'); };
  list.addEventListener('dragstart', (e) => {
    const li = e.target.closest('li');
    dragFrom = Number(li.dataset.index);
    e.dataTransfer.effectAllowed = 'move';
    e.dataTransfer.setData('text/plain', li.textContent);
  });
  list.addEventListener('dragover', (e) => {
    const li = e.target.closest('li');
    if (dragFrom == null || !li) return;
    e.preventDefault();
    const above = dropAt(li, e) === Number(li.dataset.index);
    unmark();
    li.classList.add(above ? 'above' : 'below');
  });
  list.addEventListener('drop', (e) => {
    const li = e.target.closest('li');
    if (dragFrom == null || !li) return;
    e.preventDefault();
    moveItem(dragFrom, dropAt(li, e));
    dragFrom = null;
    renderHighlighting();
  });
  list.addEventListener('dragend', () => { dragFrom = null; unmark(); });
  $('item-menu').addEventListener('click', (e) => {
    const act = e.target.closest('button')?.dataset.act;
    const item = items[menuItem];
    if (!act || !item) return;
    closeItemMenu();
    if (act === 'foreground' || act === 'background') {
      // The system's colour chooser, where the menu was.
      picking = act;
      const picker = $('item-colour');
      picker.value = hex(item[act] || (act === 'foreground' ? [0, 0, 0] : [255, 255, 255]));
      picker.style.left = $('item-menu').style.left;
      picker.style.top = $('item-menu').style.top;
      try { picker.showPicker(); } catch { picker.click(); }
      return;
    }
    if (act === 'unset-foreground') item.foreground = null;
    if (act === 'unset-background') item.background = null;
    if (act === 'reset' && defaults) Object.assign(item, defaults[0].find((d) => d.kind === item.kind));
    renderHighlighting();
  });
  $('item-colour').addEventListener('input', (e) => {
    const item = items[menuItem];
    if (!item || !picking) return;
    item[picking] = fromHex(e.target.value);
    renderHighlighting();
  });
  // Esc closes the menu, not the dialog under it.
  $('settings-dialog').addEventListener('cancel', (e) => {
    if ($('item-menu').hidden) return;
    e.preventDefault();
    closeItemMenu();
  });
  document.addEventListener('pointerdown', (e) => {
    if (!$('item-menu').contains(e.target)) closeItemMenu();
  });
  $('reset-1').addEventListener('click', () => { if (defaults) { items = structuredClone(defaults[0]); renderHighlighting(); } });
  $('reset-2').addEventListener('click', () => { if (defaults) { items = structuredClone(defaults[1]); renderHighlighting(); } });
  // At once: what was worked before is the log's, not a setting.
  $('rescan-log').addEventListener('click', () => send('rescan_log'));
}

// The country filter's two lists and its continents as the dialog has them: a country is on one
// of them at most.
let lists = null;

const listOf = (prefix) => ['excluded', 'wanted'].find((list) => lists[list].includes(prefix)) ?? null;

// Put the country on `list`, which takes it off the other; with no list, off both.
function putCountry(prefix, list) {
  for (const other of ['excluded', 'wanted']) lists[other] = lists[other].filter((p) => p !== prefix);
  if (list) lists[list].push(prefix);
}

// The rows the list shows: found by what is typed, of the list picked. A prefix kept from
// another cty.dat has no country to stand beside: it is shown first, so that it can be unticked.
function countryRows() {
  const known = new Set(view.countries.map((c) => c.prefix));
  const strays = [...lists.excluded, ...lists.wanted].filter((p) => !known.has(p));
  const rows = [
    ...strays.map((prefix) => ({ label: t('not_in_cty', prefix), prefix })),
    ...view.countries.map((c) => ({ label: `${c.name}  (${c.prefix})`, prefix: c.prefix })),
  ];
  const typed = $('find-country').value.trim().toLowerCase();
  const shown = document.querySelector('input[name=countries-shown]:checked').value;
  return rows.filter((r) => r.label.toLowerCase().includes(typed) && (shown === 'all' || listOf(r.prefix) === shown));
}

function renderCountries() {
  if (!lists) return;
  $('find-country').placeholder = t('find_country');
  $('show-excluded').textContent = t('show_excluded', lists.excluded.length);
  $('show-wanted').textContent = t('show_wanted', lists.wanted.length);
  $('no-cty').hidden = view.countries.length > 0;
  $('hunt-empty').hidden = !$('set-hunt').checked || lists.wanted.length > 0;
  renderContinents($('set-continents'), lists.continents, true);
  const rows = countryRows().map(({ label, prefix }) => {
    const li = document.createElement('li');
    const on = listOf(prefix);
    for (const [list, name] of [['excluded', 'exclude_country'], ['wanted', 'hunt_country']]) {
      const box = document.createElement('input');
      box.type = 'checkbox';
      box.checked = on === list;
      box.dataset.list = list;
      box.dataset.prefix = prefix;
      box.setAttribute('aria-label', t(name, label));
      li.append(box);
    }
    const name = document.createElement('span');
    name.textContent = label;
    li.append(name);
    return li;
  });
  $('countries').replaceChildren(...rows);
}

function openSettings() {
  send('list_devices');
  send('list_rigs');
  const s = view.settings;
  for (const el of $('settings-form').querySelectorAll('[data-path]')) {
    const v = getPath(s, el.dataset.path);
    if (el.type === 'checkbox') el.checked = !!v;
    else if (el.type === 'radio') el.checked = el.value === String(v);
    else if (el.dataset.kind === 'list' || el.dataset.kind === 'names') el.value = (v || []).join(el.tagName === 'TEXTAREA' ? '\n' : ' ');
    else el.value = v ?? '';
  }
  renderSpecialOp();
  renderClockSync();
  macros = { list: [...(s.macros || [])], picked: new Set(), from: null };
  renderMacros();
  $('new-macro').value = '';
  fillDevices();
  fillRigs(rigValue(s.rig), rigName(s.rig));
  $('poll-interval').value = Math.min(99, Math.max(0.1, s.rig.poll_ms / 1000)).toFixed(1);
  testing = null;
  items = structuredClone(s.highlighting.items);
  renderHighlighting();
  $('enable-alerts').setAttribute('aria-pressed', String(s.alerts.enabled));
  for (const box of document.querySelectorAll('#set-alerts input[data-sound]')) box.checked = s.alerts.sounds.includes(box.dataset.sound);
  closeItemMenu();
  const { excluded, wanted, continents } = structuredClone(s.filter);
  lists = { excluded, wanted, continents };
  $('find-country').value = '';
  document.querySelector('input[name=countries-shown][value=all]').checked = true;
  renderCountries();
  $('settings-lang').value = lang;
  $('qrz-password').value = '';
  $('config-dir').textContent = t('config_dir', view.config_dir);
  const sep = view.config_dir.includes('\\') ? '\\' : '/';
  $('save-dir').placeholder = view.config_dir + sep + 'save';
  $('settings-dialog').showModal();
  renderRadio();
}

// The settings as the dialog has them.
function formSettings() {
  const s = structuredClone(view.settings);
  for (const el of $('settings-form').querySelectorAll('[data-path]')) {
    let v;
    if (el.type === 'radio') {
      if (!el.checked) continue;
      v = el.dataset.kind === 'bool' ? el.value === 'true' : el.value;
    } else if (el.type === 'checkbox') v = el.checked;
    else if (el.dataset.kind === 'number') v = Number(el.value);
    else if (el.dataset.kind === 'device') v = el.value || null;
    else if (el.dataset.kind === 'path') v = el.value.trim() || null;
    else if (el.dataset.kind === 'list') v = el.value.split(/[\s,;]+/).filter(Boolean).map((x) => x.toUpperCase());
    else if (el.dataset.kind === 'names') v = el.value.split(/[\s,;]+/).filter(Boolean);
    else v = el.value.trim();
    setPath(s, el.dataset.path, v);
  }
  readRig(s.rig);
  s.macros = [...macros.list];
  s.highlighting.items = items;
  Object.assign(s.filter, lists);
  s.alerts.enabled = $('enable-alerts').getAttribute('aria-pressed') === 'true';
  s.alerts.sounds = [...document.querySelectorAll('#set-alerts input[data-sound]:checked')].map((box) => box.dataset.sound);
  return s;
}

function saveSettings() {
  const s = formSettings();
  // The language is the engine's, one for the page and the window.
  s.lang = $('settings-lang').value;
  send({ settings: s });
  // The settings saved end "Test CAT" in the engine.
  testing = null;
  const password = $('qrz-password').value;
  if (password) send({ qrz_password: password });
  $('qrz-password').value = '';
  setLang(s.lang);
}

// ---------------------------------------------------------------- "Log QSO"

const two = (n) => String(n).padStart(2, '0');

// A moment as the "Log QSO" window writes it, UTC: dd/MM/yyyy HH:mm:ss.
function logTime(ms) {
  const d = new Date(ms);
  return `${two(d.getUTCDate())}/${two(d.getUTCMonth() + 1)}/${d.getUTCFullYear()} `
    + `${two(d.getUTCHours())}:${two(d.getUTCMinutes())}:${two(d.getUTCSeconds())}`;
}

// What logTime writes, read back: milliseconds, or null for a moment there is no such.
function parseLogTime(text) {
  const m = /^\s*(\d{1,2})\/(\d{1,2})\/(\d{4})\s+(\d{1,2}):(\d{1,2}):(\d{1,2})\s*$/.exec(text);
  if (!m) return null;
  const [day, month, year, h, min, s] = m.slice(1).map(Number);
  const ms = Date.UTC(year, month - 1, day, h, min, s);
  // The 31st of April or 25 o'clock turns into another moment.
  return logTime(ms) === `${two(day)}/${two(month)}/${year} ${two(h)}:${two(min)}:${two(s)}` ? ms : null;
}

// The QSOs of the session the window was opened with: the engine's offer, the first filled in.
let logOffered = [];

function offeredText(p) {
  const r = (x) => x ?? '—';
  let text = `${p.call}  ${r(p.rst_sent)} / ${r(p.rst_rcvd)}`;
  if (p.started_ms != null) text += '  ' + logTime(p.started_ms).slice(11);
  if (p.logged) text += '  ✔';
  return text;
}

// The QSO with p: its DX Call, DX Grid, reports and start.
function takeQso(p) {
  $('log-call').value = p.call;
  $('log-grid').value = p.grid || '';
  $('log-sent').value = p.rst_sent || '';
  $('log-rcvd').value = p.rst_rcvd || '';
  if (p.started_ms != null) $('log-start').value = logTime(p.started_ms);
}

// "Log QSO": the window, filled with the QSO the engine offers first, "Tx power" and "Comments" as
// "Retain" kept them. It leaves Tx alone: a QSO left before is logged while the next one goes on.
function openLog() {
  const s = view.settings;
  const now = nowMs();
  const period = s.mode === 'FT4' ? 7500 : 15000;
  logOffered = (view.qso && view.qso.log) || [];
  for (const id of ['log-call', 'log-grid', 'log-sent', 'log-rcvd', 'log-name']) $(id).value = '';
  // With no QSO to take it from, the start of the period now.
  $('log-start').value = logTime(now - (now % period));
  $('log-end').value = logTime(now);
  $('log-mode').value = s.mode;
  $('log-freq').value = ((s.dial_hz + s.tx_hz) / 1e6).toFixed(6);
  const kept = s.log_window || {};
  $('log-keep-power').checked = !!kept.keep_tx_power;
  $('log-power').value = kept.keep_tx_power ? kept.tx_power : '';
  $('log-keep-comment').checked = !!kept.keep_comment;
  $('log-comment').value = kept.keep_comment ? kept.comment : '';
  const pick = $('log-pick');
  pick.replaceChildren(new Option(t('log_pick'), ''), ...logOffered.map((p, i) => new Option(offeredText(p), String(i))));
  pick.hidden = logOffered.length === 0;
  if (logOffered.length) takeQso(logOffered[0]);
  checkLog();
  $('log-dialog').showModal();
}

// What OK sends, or what is wrong with the fields. The engine checks the callsign itself.
function logEntry() {
  const call = $('log-call').value.trim().toUpperCase();
  if (!call) return { wrong: t('log_no_call') };
  const start = parseLogTime($('log-start').value);
  if (start == null) return { wrong: t('log_bad_time', t('log_start')) };
  const end = parseLogTime($('log-end').value);
  if (end == null) return { wrong: t('log_bad_time', t('log_end')) };
  const hz = dialFromText($('log-freq').value);
  if (hz == null) return { wrong: t('log_bad_freq') };
  const grid = $('log-grid').value.trim();
  if (grid && !/^[A-R]{2}\d{2}([A-X]{2})?$/i.test(grid)) return { wrong: t('log_bad_grid') };
  const text = (id) => $(id).value.trim();
  return {
    entry: {
      call, grid: grid || null, mode: $('log-mode').value, start_ms: start, end_ms: end, freq_hz: hz,
      rst_sent: text('log-sent'), rst_rcvd: text('log-rcvd'),
      tx_power: text('log-power'), comment: text('log-comment'), name: text('log-name'),
      keep_tx_power: $('log-keep-power').checked, keep_comment: $('log-keep-comment').checked,
    },
  };
}

// How far the exchange with p went: the first thing missing for the program to log it by itself
// (rule 6), or that it is in the log already.
function exchangeSaid(p) {
  if (p.logged) return [t(p.site_waiting ? 'log_logged_waiting' : 'log_logged', p.call), true];
  if (p.rst_rcvd == null) return [t('log_no_report'), true];
  if (p.rst_sent == null) return [t('log_not_sent'), true];
  if (!p.acked) return [t('log_not_acked'), true];
  if (!p.rogered) return [t('log_not_rogered'), true];
  return [t('log_complete'), false];
}

// The band by the frequency, the line under the fields, and "OK" while they make a QSO.
function checkLog() {
  const hz = dialFromText($('log-freq').value);
  const band = hz && view.frequencies.find((f) => Math.abs(f.hz - hz) < 500000);
  $('log-band').textContent = band ? band.band : '';
  const { entry, wrong } = logEntry();
  let [text, warn] = [wrong || '', !!wrong];
  const p = entry && logOffered.find((o) => o.call.toUpperCase() === entry.call);
  if (p) [text, warn] = exchangeSaid(p);
  $('log-said').textContent = text;
  $('log-said').classList.toggle('warning', warn);
  $('log-ok').disabled = !entry;
}

// ---------------------------------------------------------------- wiring

function dialFromText(text) {
  const v = parseFloat(String(text).replace(',', '.'));
  if (!Number.isFinite(v) || v <= 0) return null;
  // 14.074 is megahertz; 14074 kilohertz.
  return Math.round(v >= 1000 ? v * 1000 : v * 1e6);
}

// The menu bar, as the window's: a menu opens on a click on its name and closes on a choice in
// it, a click elsewhere or Esc; while one is open, pointing at another's name opens that one.
let opened = null; // the name of the menu open
function openDropdown(title) {
  closeDropdown();
  opened = title;
  title.setAttribute('aria-expanded', 'true');
  $(title.getAttribute('aria-controls')).hidden = false;
}

function closeDropdown() {
  if (!opened) return;
  opened.setAttribute('aria-expanded', 'false');
  $(opened.getAttribute('aria-controls')).hidden = true;
  opened = null;
}

// "Select", by "Save Directory" or in "Open recordings": the folder dialog of the window, from
// the folders the engine lists (`browse`). A click picks a line, a double click goes into a folder
// or takes a file; "Select" takes what is picked, or the folder itself.
let browsing = null;
function browse(purpose, dir) {
  browsing = { purpose, folder: null, picked: null };
  $('browse-title').textContent = t(purpose === 'save' ? 'save_directory' : 'open_recordings').replace(/…$/, '');
  $('browse-list').replaceChildren();
  $('browse-path').value = '';
  $('browse-places').replaceChildren(new Option(t('places'), ''));
  $('browse-dialog').showModal();
  send({ browse: { dir: dir || null, wav: purpose === 'open' } });
}

function inFolder(name) {
  const path = browsing.folder.path;
  const sep = path.includes('\\') ? '\\' : '/';
  return path + (path.endsWith(sep) ? '' : sep) + name;
}

function renderFolder() {
  const f = browsing.folder;
  $('browse-path').value = f.path;
  $('browse-up').disabled = !f.parent;
  $('browse-places').replaceChildren(new Option(t('places'), ''), ...f.places.map((p) => new Option(p, p)));
  const sep = f.path.includes('\\') ? '\\' : '/';
  const lines = [...f.folders.map((n) => [n, true]), ...f.wavs.map((n) => [n, false])].map(([name, folder]) => {
    const li = document.createElement('li');
    li.setAttribute('role', 'option');
    li.setAttribute('aria-selected', String(browsing.picked === name));
    li.textContent = folder ? name + sep : name;
    li.dataset.name = name;
    if (folder) li.dataset.folder = '';
    return li;
  });
  $('browse-list').replaceChildren(...lines);
}

function browseChosen(path) {
  const purpose = browsing.purpose;
  browsing = null;
  $('browse-dialog').close();
  $(purpose === 'save' ? 'save-dir' : 'open-path').value = path;
}

function wireBrowse() {
  $('save-dir-select').addEventListener('click', () => browse('save', $('save-dir').value.trim()));
  $('open-select').addEventListener('click', () => {
    // The folder of a file typed in, or the folder itself.
    const typed = $('open-path').value.trim();
    browse('open', /\.wav$/i.test(typed) ? typed.replace(/[\\/][^\\/]*$/, '') : typed);
  });
  const go = (dir) => {
    if (browsing && dir) send({ browse: { dir, wav: browsing.purpose === 'open' } });
  };
  $('browse-up').addEventListener('click', () => go(browsing && browsing.folder && browsing.folder.parent));
  $('browse-places').addEventListener('change', (e) => {
    go(e.target.value);
    e.target.value = '';
  });
  $('browse-path').addEventListener('keydown', (e) => {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    go(e.target.value.trim());
  });
  const line = (e) => e.target.closest('#browse-list li');
  $('browse-list').addEventListener('click', (e) => {
    const li = line(e);
    if (!li || !browsing) return;
    browsing.picked = li.dataset.name;
    for (const other of $('browse-list').children) other.setAttribute('aria-selected', String(other === li));
  });
  $('browse-list').addEventListener('dblclick', (e) => {
    const li = line(e);
    if (!li || !browsing || !browsing.folder) return;
    if ('folder' in li.dataset) go(inFolder(li.dataset.name));
    else browseChosen(inFolder(li.dataset.name));
  });
  $('browse-form').addEventListener('submit', (e) => {
    e.preventDefault();
    if (!browsing || !browsing.folder) return;
    browseChosen(browsing.picked ? inFolder(browsing.picked) : browsing.folder.path);
  });
  $('browse-dialog').addEventListener('close', () => { browsing = null; });
}

function openRecordings() {
  // What was opened last, here or in the window: the engine keeps it.
  const r = view ? view.settings.recordings : { path: '', realtime: false };
  $('open-path').value = r.path;
  $('open-realtime').checked = r.realtime;
  $('open-dialog').showModal();
}

function wire() {
  buildTxRows();
  wireBrowse();
  // A narrow window's names of columns go sideways with its lines.
  for (const lines of document.querySelectorAll('.window .lines')) {
    const head = lines.previousElementSibling;
    lines.addEventListener('scroll', () => { head.scrollLeft = lines.scrollLeft; }, { passive: true });
  }
  for (const title of document.querySelectorAll('.menu-title')) {
    title.addEventListener('click', () => (opened === title ? closeDropdown() : openDropdown(title)));
    title.addEventListener('pointerenter', () => { if (opened && opened !== title) openDropdown(title); });
  }
  for (const menu of document.querySelectorAll('.dropdown')) menu.addEventListener('change', closeDropdown);
  $('open-keys').textContent = /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘O' : 'Ctrl+O';
  for (const r of document.querySelectorAll('input[name=menu-mode]')) {
    r.addEventListener('change', () => send({ mode: r.value }));
  }
  // The menu "Decode": the depth.
  for (const r of document.querySelectorAll('input[name=menu-depth]')) {
    r.addEventListener('change', () => {
      const decoding = { ...view.settings.decoding, depth: r.value };
      send({ settings: { ...view.settings, decoding } });
    });
  }
  // The menu "Save".
  for (const r of document.querySelectorAll('input[name=menu-save]')) {
    r.addEventListener('change', () => {
      const save = { ...view.settings.save, periods: r.value };
      send({ settings: { ...view.settings, save } });
    });
  }
  $('save-remove').addEventListener('change', (e) => {
    const save = { ...view.settings.save, remove_after_30_days: e.target.checked };
    send({ settings: { ...view.settings, save } });
  });
  for (const r of document.querySelectorAll('input[name=menu-all-txt]')) {
    r.addEventListener('change', () => {
      const save = { ...view.settings.save, all_txt: r.value };
      send({ settings: { ...view.settings, save } });
    });
  }
  $('band').addEventListener('change', (e) => { if (e.target.value) send({ dial: Number(e.target.value) }); });
  $('dial').addEventListener('change', (e) => {
    const hz = dialFromText(e.target.value);
    if (hz) send({ dial: hz });
    else renderSettings();
  });
  $('rx-hz').addEventListener('change', (e) => send({ rx_frequency: Number(e.target.value) }));
  $('tx-hz').addEventListener('change', (e) => send({ tx_frequency: Number(e.target.value) }));
  $('free-freq').addEventListener('click', () => send('free_frequency'));
  // A right-click turns "Keep Tx on a quiet frequency" on or off: green while it is on.
  $('free-freq').addEventListener('contextmenu', (e) => {
    e.preventDefault();
    const s = view.settings;
    send({ settings: { ...s, free_freq: { ...s.free_freq, follow: !s.free_freq.follow } } });
  });
  $('mode-now').addEventListener('click', () => send('mode_now'));
  // A right-click on "Mode switching" makes it "Smart Mode Switching", or plain again.
  $('ms-label').addEventListener('contextmenu', (e) => {
    e.preventDefault();
    const s = view.settings;
    send({ settings: { ...s, mode_switch: { ...s.mode_switch, smart: !s.mode_switch.smart } } });
  });
  $('hold-tx').addEventListener('change', (e) => send({ settings: { ...view.settings, hold_tx: e.target.checked } }));
  $('cq-only').addEventListener('change', (e) => send({ settings: { ...view.settings, cq_only: e.target.checked } }));
  $('hound').addEventListener('click', () => send({ settings: { ...view.settings, hound: !view.settings.hound } }));
  $('rx-all').addEventListener('change', (e) => send({ settings: { ...view.settings, rx_all_freqs: e.target.checked } }));
  $('special-op').addEventListener('change', renderSpecialOp);
  $('set-clock-sync').addEventListener('change', renderClockSync);
  wireHighlighting();
  $('set-radio').addEventListener('input', renderRadio);
  $('set-radio').addEventListener('change', renderRadio);
  $('test-cat').addEventListener('click', () => {
    testCat(formSettings().rig);
    renderRadio();
  });
  $('test-ptt').addEventListener('click', () => {
    const rig = formSettings().rig;
    const tested = testing !== null && same(testing, rig);
    if (!tested) testCat(rig);
    send({ test_ptt: !(tested && view.rig.ptt) });
  });
  // "Update Hamlib" and "Revert Update" act at once, not by "OK".
  $('update-hamlib').addEventListener('click', () => send('update_hamlib'));
  $('revert-hamlib').addEventListener('click', () => send('revert_hamlib_update'));
  // Closed without "OK": the settings' own transceiver back.
  $('settings-dialog').addEventListener('close', () => {
    if (testing) send({ test_cat: null });
    testing = null;
  });
  // "Enable AP", of the menu "Decode".
  $('ap').addEventListener('change', (e) => {
    const decoding = { ...view.settings.decoding, ap: e.target.checked };
    send({ settings: { ...view.settings, decoding } });
  });
  // "AGCc".
  $('agcc').addEventListener('change', (e) => {
    const decoding = { ...view.settings.decoding, agcc: e.target.checked };
    send({ settings: { ...view.settings, decoding } });
  });
  $('tx-first').addEventListener('change', (e) => send({ tx_first: e.target.checked }));
  $('auto-cq').addEventListener('change', (e) => send({ automation: e.target.checked ? 'auto_cq' : 'manual' }));
  $('auto-call').addEventListener('change', (e) => send({ automation: e.target.checked ? 'auto_call' : 'manual' }));
  $('auto-queue').addEventListener('change', (e) => send({ automation: e.target.checked ? 'auto_queue' : 'manual' }));
  $('stop').addEventListener('click', () => send({ monitor: false }));
  $('monitor').addEventListener('click', () => send({ monitor: view.listening !== 'sound_card' }));
  // "Erase": a click clears the right window, a second click within half a second
  // both (1 and 2 as in the engine's `Erase`).
  let erased = 0;
  $('erase').addEventListener('click', () => {
    const now = Date.now();
    send({ erase: now - erased < 500 ? 2 : 1 });
    erased = now;
  });
  // "Enable Tx" lit, a click takes the permission away.
  $('enable-tx').addEventListener('click', () => send(view.qso && view.qso.tx_enabled ? 'halt_tx' : 'enable_tx'));
  $('decode').addEventListener('click', () => send('decode_again'));
  $('halt-tx').addEventListener('click', () => send('halt_tx'));
  $('tune').addEventListener('click', () => send({ tune: !view.tuning }));
  // "Pwr": sent when let go, so the settings are not written at every step.
  $('pwr').addEventListener('input', showPwr);
  // The meter and the scale of "Pwr" follow the panel's height.
  new ResizeObserver(() => { renderLevel(); drawPwrScale(); }).observe($('level-meter'));
  new ResizeObserver(drawPwrScale).observe($('pwr-scale'));
  $('pwr').addEventListener('change', (e) => send({ tx_level: Number(e.target.value) }));
  $('pounce').addEventListener('change', (e) => send({ pounce: e.target.checked }));
  $('generate').addEventListener('click', () => send('generate_messages'));
  // The queue: a station by a double-click or Enter, the first waiting by "Next caller".
  const caller = (e) => e.target.closest('.caller')?.dataset.call;
  $('callers').addEventListener('dblclick', (e) => { if (caller(e)) send({ caller: caller(e) }); });
  $('callers').addEventListener('keydown', (e) => { if (e.key === 'Enter' && caller(e)) send({ caller: caller(e) }); });
  $('next-caller').addEventListener('click', () => {
    const first = ((view && view.qso && view.qso.callers) || []).find(waits);
    if (first) send({ caller: first.call });
  });
  const partner = () => (view.qso && view.qso.partner) || null;
  entry($('dx-call'), () => (partner() ? partner().call : ''), (call) => send({ dx_call: call }));
  // What is not a square is not taken.
  entry($('dx-grid'), () => (partner() && partner().grid) || '', (text) => {
    const grid = text.trim();
    if (!grid) send({ dx_grid: null });
    else if (/^[A-R]{2}[0-9]{2}([A-X]{2})?$/i.test(grid)) send({ dx_grid: grid });
    else renderQso();
  });
  $('report').addEventListener('change', (e) => {
    const db = Math.round(Number(e.target.value));
    if (Number.isFinite(db)) send({ report: Math.max(-50, Math.min(49, db)) });
  });
  $('reset-counters').addEventListener('click', () => send('reset_counters'));
  $('filter-exclude').addEventListener('change', (e) => setFilter((f) => { f.exclude = e.target.checked; }));
  $('filter-hunt').addEventListener('change', (e) => setFilter((f) => { f.hunt = e.target.checked; }));
  continentButtons($('filter-continents'), (c) => setFilter((f) => { f.continents = toggled(f.continents, c); }));
  // The tab "Ignore".
  $('auto-ignore').addEventListener('change', (e) => {
    const ignore = { ...view.settings.ignore, auto: e.target.checked };
    send({ settings: { ...view.settings, ignore } });
  });
  $('add-ignore').addEventListener('click', () => send('ignore_dx_call'));
  $('keep-ignored').addEventListener('click', () => send('keep_ignored'));
  $('clear-ignored').addEventListener('click', () => send('clear_ignored'));
  // The list as written is set when the box is left; Esc leaves it as it was.
  const ignored = $('ignored');
  ignored.addEventListener('change', () => {
    const calls = ignored.value.split(/[\s,;]+/).filter(Boolean);
    if (calls.join('\n') !== (view.ignored || []).join('\n')) send({ ignore_list: calls });
  });
  ignored.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      ignored.value = (view.ignored || []).join('\n');
      ignored.blur();
    }
  });
  // The filtering.
  for (const el of document.querySelectorAll('#filtering, #tab-filtering .news input, #tab-prefixes :is(select, input, textarea), #min-signal')) {
    el.addEventListener('change', sendFiltering);
  }
  // The tab "Alerts", and the settings' tab "Alerts".
  for (const el of document.querySelectorAll('#tab-alerts .news input, #custom-alerts')) {
    el.addEventListener('change', sendAlerts);
  }
  $('enable-alerts').addEventListener('click', (e) => {
    e.currentTarget.setAttribute('aria-pressed', String(e.currentTarget.getAttribute('aria-pressed') !== 'true'));
  });
  $('test-alert').addEventListener('click', () => send('test_alert'));
  // A browser plays nothing before the page is used: the first click lets it.
  document.addEventListener('pointerdown', () => {
    if (LOOPBACK) return;
    sounds ??= new AudioContext();
    sounds.resume();
  });
  // The tab "Others".
  for (const id of ['ms-enabled', 'ms-auto-call', 'ms-auto-cq', 'ms-alternate', 'treat-73', 'priority']) {
    $(id).addEventListener('change', sendOthers);
  }
  // The menu of a decode.
  $('ignore-station').addEventListener('click', () => {
    if (menuFor != null) send({ ignore_decode: menuFor });
    closeMenu();
  });
  document.addEventListener('pointerdown', (e) => {
    if (!$('line-menu').contains(e.target)) closeMenu();
    if (opened && !opened.parentElement.contains(e.target)) closeDropdown();
  });
  wireMacros();
  // The keys, as the window has them: Esc halts Tx, F2 opens the settings, Ctrl+O the
  // recordings, Ctrl+L looks the partner up in CALL3.TXT and makes the messages again, Alt+1–6
  // send that message of tab "1" now and Ctrl+1–6 next. A dialog takes Esc for
  // itself, and an open menu is only closed by it. A browser may keep Ctrl or Alt with a digit
  // for its own tabs, and the page then never hears them.
  document.addEventListener('keydown', (e) => {
    if (document.querySelector('dialog[open]')) return;
    if (e.key === 'Escape') {
      const menu = opened || !$('line-menu').hidden;
      closeMenu();
      closeDropdown();
      if (!menu) send('halt_tx');
    } else if (e.key === 'F2') {
      e.preventDefault();
      if (view) openSettings();
    } else if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'o') {
      e.preventDefault();
      openRecordings();
    } else if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'l') {
      if (!view || !view.qso || !view.qso.partner) return;
      e.preventDefault();
      send('lookup_call3');
      send('generate_messages');
    } else if (/^Digit[1-6]$/.test(e.code) && !e.shiftKey && e.altKey !== (e.ctrlKey || e.metaKey)) {
      const row = txRows[Number(e.code.slice(5)) - 1];
      // As the buttons: none without the automaton's state, a Hound's Tx1 and Tx3 alone.
      if (!view || !view.qso || row.now.disabled) return;
      e.preventDefault();
      send(e.altKey ? { now: row.radio.value } : { select: row.radio.value });
    }
  });
  // A window that follows its lines stays at its bottom when it is made lower or higher.
  const keepDown = new ResizeObserver((entries) => {
    for (const { target } of entries) {
      if (following.get(target) ?? true) target.scrollTop = target.scrollHeight;
    }
  });
  for (const box of [$('band-activity'), $('rx-frequency')]) {
    box.addEventListener('scroll', closeMenu);
    box.addEventListener('scroll', () => follow(box), { passive: true });
    keepDown.observe(box);
  }
  // "Lookup" and "Add" for CALL3.TXT. A right-click looks the callsign up on QRZ.com or
  // HamQTH, and so does a double-click on "Lookup" on QRZ.com.
  const site = (url) => (e) => {
    e.preventDefault();
    const p = view && view.qso && view.qso.partner;
    if (p) window.open(url + encodeURIComponent(p.call), '_blank', 'noopener');
  };
  $('lookup-call3').addEventListener('click', () => send('lookup_call3'));
  $('lookup-call3').addEventListener('dblclick', site('https://www.qrz.com/db/'));
  $('lookup-call3').addEventListener('contextmenu', site('https://www.qrz.com/db/'));
  $('add-call3').addEventListener('click', () => send({ add_to_call3: { replace: false } }));
  $('add-call3').addEventListener('contextmenu', site('https://www.hamqth.com/'));
  $('call3-form').addEventListener('submit', (e) => {
    e.preventDefault();
    send({ add_to_call3: { replace: true } });
    $('call3-dialog').close();
  });
  $('heard-by-ask').addEventListener('change', (e) => {
    const s = view.settings;
    send({ settings: { ...s, psk_reporter: { ...s.psk_reporter, heard_by: e.target.checked } } });
  });
  $('lookup-form').addEventListener('submit', (e) => {
    e.preventDefault();
    const call = $('lookup-call').value.trim().toUpperCase();
    if (call) send({ lookup: call });
  });

  for (const el of [waterfall, $('scale'), spec2d]) {
    el.addEventListener('click', clickFrequency);
    el.addEventListener('contextmenu', clickFrequency);
    // A double click decodes the last period again where its clicks put Rx.
    el.addEventListener('dblclick', () => { if (view && !view.decoding) send('decode_again'); });
  }
  window.addEventListener('resize', setupWaterfall);
  // A new scale of the screen, on another monitor, draws the waterfall anew even where the
  // window keeps its size in CSS pixels.
  const rescaled = () => {
    matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`).addEventListener(
      'change',
      () => {
        setupWaterfall();
        rescaled();
      },
      { once: true },
    );
  };
  rescaled();
  $('wf-controls').addEventListener('change', (e) => sendWaterfall({ controls: e.target.checked }));
  $('wide-graph').addEventListener('change', (e) => sendWaterfall({ hidden: !e.target.checked }));
  $('dark-style').addEventListener('change', (e) => send({ settings: { ...view.settings, dark_style: e.target.checked } }));
  const number = (id, key) => $(id).addEventListener('change', (e) => {
    const v = parseInt(e.target.value, 10);
    if (Number.isFinite(v)) sendWaterfall({ [key]: v });
  });
  number('wf-start', 'start_hz');
  number('wf-bpp', 'bins_per_pixel');
  number('wf-avg', 'average');
  number('wf-gain', 'gain');
  number('wf-zero', 'zero');
  $('wf-palette').addEventListener('change', (e) => sendWaterfall({ palette: e.target.value }));
  $('wf-flatten').addEventListener('change', (e) => sendWaterfall({ flatten: e.target.checked }));
  number('wf-smooth', 'smooth');
  number('wf-spec-percent', 'spec_percent');
  number('wf-spec-gain', 'spec_gain');
  number('wf-spec-zero', 'spec_zero');
  $('wf-stamp').addEventListener('change', (e) => sendWaterfall({ timestamp: e.target.value }));
  $('wf-spec').addEventListener('change', (e) => sendWaterfall({ spec: e.target.value }));
  $('wf-bars').addEventListener('change', (e) => sendWaterfall({ bars: e.target.checked }));
  $('wf-freq').addEventListener('change', (e) => sendWaterfall({ freq: e.target.checked }));
  for (const el of [waterfall, spec2d]) {
    el.addEventListener('mousemove', (e) => { hoverX = e.clientX - el.getBoundingClientRect().left; drawOverlay(); });
    el.addEventListener('mouseleave', () => { hoverX = null; drawOverlay(); });
  }
  // Captured, so a key or a click anywhere counts, whatever handles it after.
  document.addEventListener('keydown', activity, true);
  document.addEventListener('pointerdown', activity, true);

  for (const tab of document.querySelectorAll('.tab')) {
    tab.addEventListener('click', () => {
      for (const other of document.querySelectorAll('.tab')) {
        other.classList.toggle('active', other === tab);
        $(other.dataset.tab).hidden = other !== tab;
      }
    });
  }
  document.querySelector('.tab').classList.add('active');

  const settingsTabs = document.querySelectorAll('.settings-tabs [role=tab]');
  for (const tab of settingsTabs) {
    tab.addEventListener('click', () => {
      for (const other of settingsTabs) {
        const on = other === tab;
        other.classList.toggle('active', on);
        other.setAttribute('aria-selected', on);
        $(other.dataset.page).hidden = !on;
      }
    });
  }
  // "Country Filter": the two lists of countries.
  continentButtons($('set-continents'), (c) => { lists.continents = toggled(lists.continents, c); renderCountries(); });
  $('find-country').addEventListener('input', renderCountries);
  // Enter in a box of the dialog is its "OK": not in the one a country is looked for with.
  $('find-country').addEventListener('keydown', (e) => { if (e.key === 'Enter') e.preventDefault(); });
  for (const shown of document.querySelectorAll('input[name=countries-shown]')) shown.addEventListener('change', renderCountries);
  $('set-hunt').addEventListener('change', renderCountries);
  $('untick-shown').addEventListener('click', () => {
    for (const row of countryRows()) putCountry(row.prefix, null);
    renderCountries();
  });
  $('countries').addEventListener('change', (e) => {
    const { list, prefix } = e.target.dataset;
    putCountry(prefix, e.target.checked ? list : null);
    renderCountries();
    // The list is drawn anew: the tick just made keeps the keyboard.
    const ticks = [...$('countries').querySelectorAll('input')];
    ticks.find((b) => b.dataset.list === list && b.dataset.prefix === prefix)?.focus();
  });
  $('settings-button').addEventListener('click', () => {
    closeDropdown();
    if (view) openSettings();
  });
  $('settings-form').addEventListener('submit', (e) => {
    e.preventDefault();
    saveSettings();
    $('settings-dialog').close();
  });
  $('log-qso').addEventListener('click', () => { if (view) openLog(); });
  $('log-pick').addEventListener('change', (e) => {
    const p = logOffered[Number(e.target.value)];
    if (e.target.value !== '' && p) takeQso(p);
    e.target.value = '';
    checkLog();
  });
  $('log-form').addEventListener('input', checkLog);
  $('log-form').addEventListener('submit', (e) => {
    e.preventDefault();
    const { entry } = logEntry();
    if (!entry) return;
    send({ log_qso: entry });
    $('log-dialog').close();
  });
  $('open-button').addEventListener('click', () => {
    closeDropdown();
    openRecordings();
  });
  // "Help" > "About".
  $('about-button').addEventListener('click', () => {
    closeDropdown();
    $('about-version').textContent = view.version ? `FT Station ${view.version}` : 'FT Station';
    $('about-dialog').showModal();
  });
  // "Delete all *.wav && *.c2 files in SaveDir": "Confirm Delete" names the folder.
  $('delete-saved-button').addEventListener('click', () => {
    closeDropdown();
    if (!view) return;
    const sep = view.config_dir.includes('\\') ? '\\' : '/';
    const dir = view.settings.save.dir || view.config_dir + sep + 'save';
    $('delete-ask').textContent = t('delete_saved_ask', dir);
    $('delete-dialog').showModal();
  });
  $('delete-form').addEventListener('submit', (e) => {
    e.preventDefault();
    send('delete_saved');
    $('delete-dialog').close();
  });
  $('open-form').addEventListener('submit', (e) => {
    e.preventDefault();
    const path = $('open-path').value.trim();
    if (path) send({ playback: { files: [path], realtime: $('open-realtime').checked } });
    $('open-dialog').close();
  });
  for (const b of document.querySelectorAll('dialog .cancel')) {
    b.addEventListener('click', () => b.closest('dialog').close());
  }

  // The clock and where the period is, from this machine's clock as the engine keeps it: its
  // seconds on the bar.
  setInterval(() => {
    const now = new Date(nowMs());
    $('clock').textContent = now.toISOString().slice(11, 19);
    if (view) {
      const len = view.settings.mode === 'FT4' ? 7500 : 15000;
      const ms = now.getTime() % len;
      $('period-bar').style.width = (ms / len) * 100 + '%';
      $('period-s').textContent = String(Math.floor(ms / 1000));
    }
  }, 200);
}

wire();
translate();
renderLevel();
loadPalettes();
loadDefaults();
connect();
