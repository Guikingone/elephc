//! Purpose:
//! Generated table for the strtotime codegen test: corpus strings and PHP's answers.
//!
//! Called from:
//! - `tests/codegen/strtotime_timelib.rs`.
//!
//! Key details:
//! - Regenerate with `php -n crates/elephc-tz/data/strtotime/generate_codegen.php`; never edit by hand.

/// PHP source that prints `zone|string|result` for every corpus string under UTC and Europe/Paris.
pub(super) const PROGRAM: &str = r#"<?php
$list = [
    'now',
    'today',
    'midnight',
    'noon',
    'tomorrow',
    'yesterday',
    'yesterday noon',
    'tomorrow 14:30',
    'noon tomorrow',
    'midnight tomorrow',
    'today 5pm',
    '+1 day',
    '-1 day',
    '+1 week',
    '+2 weeks',
    '+1 week 2 days',
    '+1 week 2 days 4 hours 2 seconds',
    '+1 month',
    '-1 month',
    '+1 year',
    '-1 year',
    '+1 hour',
    '+90 minutes',
    '+30 seconds',
    '+1 day ago',
    '2 days ago',
    '3 weeks ago',
    '1 month ago',
    '+1 week 2 days ago',
    'next day',
    'next week',
    'next month',
    'next year',
    'last day',
    'last week',
    'last month',
    'last year',
    'this week',
    'this month',
    'this year',
    'previous week',
    'next monday',
    'next tuesday',
    'next wednesday',
    'next thursday',
    'next friday',
    'next saturday',
    'next sunday',
    'last monday',
    'last friday',
    'last sunday',
    'this monday',
    'this friday',
    'monday',
    'tuesday',
    'wednesday',
    'thursday',
    'friday',
    'saturday',
    'sunday',
    'mon',
    'tue',
    'wed',
    'thu',
    'fri',
    'sat',
    'sun',
    'Monday',
    'FRIDAY',
    'monday next week',
    'tuesday next week',
    'sunday next week',
    'saturday this week',
    'monday this week',
    'sunday this week',
    'friday last week',
    'monday last week',
    'sunday last week',
    'monday previous week',
    'first monday of january 2022',
    'last friday of march',
    'last day of february',
    'last day of february 2021',
    'last day of feb',
    'last day of next month',
    'last day of this month',
    'last day of previous month',
    'first day of january',
    'first day of next month',
    'first day of last month',
    'first day of this month',
    'first day of next year',
    'first day of february 2024',
    'last day of february 2024',
    'first day of january 2021 noon',
    'first day of next month midnight',
    'last day of december',
    'first monday of next month',
    'second tuesday of march 2021',
    'third friday of march 2021',
    'fourth thursday of november 2023',
    'fifth monday of january 2023',
    'last wednesday of next month',
    'last sunday of march 2024 01:00',
    'last monday of february',
    'first sat of next month',
    'february',
    'feb',
    'january',
    'march',
    'april',
    'may',
    'june',
    'july',
    'august',
    'september',
    'sept',
    'october',
    'november',
    'december',
    'Feb 2021',
    'february 2021',
    '2021 february',
    'feb 29',
    'february 29 2024',
    'Feb 29, 2023',
    'Jan 5',
    'January 5th',
    'january 5th, 2020',
    '5 January',
    '5 Jan 2020',
    '5th January 2020',
    '1st of January',
    '10 September 2000',
    '10 September 2000 12:00',
    '10-Sep-2000',
    '10.09.2000',
    '25.12.2020',
    '25.12.20',
    '25-12-2020',
    '12/25/2020',
    '12/25/20',
    '12/25',
    '1/2/2003',
    '2021/12/25',
    '2021-12-25',
    '2021-1-5',
    '21-12-25',
    '2021-12',
    '2021-12-25 10:00',
    '2021-12-25 10:00:15',
    '2021-12-25 10:00:15.5',
    '2021-12-25 10:00:15.123456',
    '2021-12-25T10:00:15',
    '2021-12-25T10:00:15Z',
    '2021-12-25T10:00:15+02:00',
    '2021-12-25T10:00:15-0500',
    '2021-12-25T10:00:15.5+01:00',
    '2021-12-25 10:00:15 UTC',
    '2021-12-25 10:00:15 GMT+2',
    '2021-12-25 10:00:15 EST',
    '2021-12-25 10:00:15 CEST',
    '2021-12-25 10:00 Europe/Paris',
    '2021-07-25 10:00 Europe/Paris',
    '2021-07-25 10:00 America/New_York',
    '2021-07-25 10:00 Asia/Tokyo',
    '2021-07-25 10:00 Australia/Sydney',
    '20211225',
    '20211225T100015',
    '20211225T10:00:15',
    '2021-W05',
    '2021W05',
    '2021-W05-3',
    '2021W053',
    '2021-W53-7',
    '2021.359',
    '2021359',
    '2020-366',
    'Sat, 30 Apr 2016 17:52:13 +0200',
    'Sat, 30 Apr 2016 17:52:13 GMT',
    'Saturday, 30-Apr-16 17:52:13 UTC',
    '30/Apr/2016:17:52:13 +0200',
    '2016:04:30 17:52:13',
    '@0',
    '@86400',
    '@-86400',
    '@1700000000',
    '@1700000000.5',
    '@-1.5',
    '@1700000000.123456',
    '10pm',
    '10 pm',
    '10:30pm',
    '10:30 pm',
    '10:30:15 pm',
    '10:30 PM',
    '10.30pm',
    '12am',
    '12pm',
    '12:30am',
    '12:30pm',
    '0:30am',
    '1am',
    '11:59:59 pm',
    '10:30',
    '10:30:15',
    '10.30',
    '10:30:15.5',
    'T10:30',
    't10:30:15',
    '1030',
    't1030',
    '103015',
    '22:00',
    '23:59:60',
    '24:00',
    '00:00:60',
    '25:00',
    '10:61',
    'back of 7pm',
    'front of 7pm',
    'back of 19',
    'front of 19',
    'Dec 25 10:00',
    'Dec 25 10:00:15',
    'Dec 25 10pm',
    'dec 25 2021 10:00',
    'December 25, 2021 10:00pm',
    'Dec 25 2021',
    '25 Dec 2021 10:00',
    '25 dec',
    '25dec',
    '25 december 2021 10:00:15 +0100',
    '2021-02-30',
    '2021-02-29',
    '2021-13-01',
    '2021-00-10',
    '0000-00-00',
    '0000-00-00 00:00:00',
    '1970-01-01',
    '1969-12-31 23:59:59',
    '1900-01-01',
    '1800-06-15',
    '2038-01-19 03:14:08',
    '2100-12-31',
    '9999-12-31',
    '0001-01-01',
    '-0001-01-01',
    '+2021-01-01',
    '+10000-01-01',
    'weekday',
    'weekdays',
    '+1 weekday',
    '+3 weekdays',
    '-1 weekday',
    '-3 weekdays',
    '+5 weekdays',
    '+10 weekdays',
    '5 weekdays ago',
    'next weekday',
    'last weekday',
    '1 January',
    '1 jan',
    'jan 1',
    'Jan-01-2021',
    '2021-Jan-01',
    '01-Jan-2021',
    '1 fortnight ago',
    '+1 fortnight',
    '+1 sec',
    '+1 min',
    '+2 mins',
    '+1 usec',
    '+500 msec',
    '+1 ms',
    '-1 microsecond',
    '1 day 2 hours',
    '+1day',
    '+1 DAY',
    '1day',
    '-1.5 day',
    '++1 day',
    '+-1 day',
    '--1 day',
    '+ 1 day',
    '1 week ago monday',
    'monday 10:00',
    'monday 10am',
    'next monday 10:00',
    'last friday 5pm',
    'friday 17:00 next week',
    'tomorrow noon',
    'tomorrow midnight',
    'yesterday 14:00',
    'today 00:00',
    'now + 1 day',
    'now +1 week',
    '+1 week now',
    '2021-12-25 +1 day',
    '2021-12-25 next month',
    '2021-12-25 last day of',
    '2021-12-31 +1 month',
    '2021-01-31 +1 month',
    '2024-02-29 +1 year',
    '2024-02-29 -1 year',
    '2021-03-31 -1 month',
    'last day of 2021-02',
    'first day of 2021-02-15',
    'sat next week',
    'sun last week',
    'tuesday 12:00 this week',
    'UTC',
    'GMT',
    'EST',
    'PST',
    'CET',
    'Z',
    'z',
    '+0200',
    '-05:00',
    '+02:30',
    'GMT+3',
    'America/New_York',
    'Europe/London',
    'europe/paris',
    'EUROPE/PARIS',
    'utc',
    'Utc',
    '10:00 UTC',
    '10:00 EST',
    '10:00 +0100',
    '10:00 Europe/Paris',
    '10:00 europe/paris',
    '10:00 PST',
    '10:00 Z',
    'foo',
    'garbage',
    'yesterday foo',
    'foo bar',
    '12345',
    '99999',
    '1',
    '123',
    '2021',
    '1999',
    '21',
    '0',
    '00',
    '2021 12 25',
    'Dec',
    '12',
    '25',
    '25th',
    'the',
    'and',
    'of',
    'next',
    'last',
    'this',
    'first',
    'second',
    'tomorrow tomorrow',
    'now now',
    '2021-12-25 2021-12-26',
    '10:00 11:00',
    '10:00 UTC UTC',
    'UTC UTC',
    'UTC EST',
    'UTC EST CET',
    '@123 @456',
    '@abc',
    '@',
    '.',
    ',',
    ';',
    '//',
    '--',
    '(',
    ')',
    '(UTC)',
    '(EST)',
    '2021-12-25 (UTC)',
    '10:00 (EST)',
    '2021-12-25 10:00 (Europe/Paris)',
    '1 day  ago',
    '+1  day',
    '+1	day',
    '	2021-12-25',
    '  tomorrow',
    'yesterday,tomorrow',
    'tomorrow, noon',
    'tomorrow . noon',
    'Saturday 15 Dec 2018',
    'Mon, 15 Aug 2005 15:52:01 +0000',
    '15 Aug 2005 15:52:01 +0000',
    'Monday, 15-Aug-05 15:52:01 UTC',
    'Mon Aug 15 15:52:01 2005',
    'Mon Aug 15 15:52:01 UTC 2005',
    '2005-08-15T15:52:01+00:00',
    '2005-08-15T15:52:01.000+00:00',
    '1 Jan 70',
    '1 Jan 69',
    '1 Jan 99',
    '1 Jan 00',
    '1/1/70',
    '1/1/69',
    '70-01-01',
    '69-01-01',
    '00-01-01',
    '99-12-31',
    'tenth day',
    'twelfth month',
    'eighth day',
    'next eight',
    '+1 eight',
    'monday +1 week',
    'friday next week 12:00',
    'next month first day',
    'first day',
    'last day',
    'first day of',
    'last day of',
    'first monday',
    'first monday of',
    'tomorrow first day of next month',
    'noon first day of january',
    'sixth sunday of 2021',
    'seventh monday of may',
    'last tue of nov 2021',
    'last Sat of Oct',
    '2 monday ago',
    '+2 mondays',
    '-2 fridays',
    '2 sundays',
    'next 3 days',
    '3 days next',
    '+1 month last day of',
    '+1 month first day of',
    'last day of +1 month',
    'first day of -1 month',
    'monday first day of next month',
];
foreach (['UTC', 'Europe/Paris'] as $z) {
    date_default_timezone_set($z);
    foreach ($list as $s) {
        $r = strtotime($s, 1700000000);
        echo $z, '|', $s, '|', $r === false ? 'false' : $r, "\n";
    }
}
"#;

/// PHP's (`php -n`) output for [`PROGRAM`].
pub(super) const EXPECTED: &str = r####"UTC|now|1700000000
UTC|today|1699920000
UTC|midnight|1699920000
UTC|noon|1699963200
UTC|tomorrow|1700006400
UTC|yesterday|1699833600
UTC|yesterday noon|1699876800
UTC|tomorrow 14:30|1700058600
UTC|noon tomorrow|1700006400
UTC|midnight tomorrow|1700006400
UTC|today 5pm|1699981200
UTC|+1 day|1700086400
UTC|-1 day|1699913600
UTC|+1 week|1700604800
UTC|+2 weeks|1701209600
UTC|+1 week 2 days|1700777600
UTC|+1 week 2 days 4 hours 2 seconds|1700792002
UTC|+1 month|1702592000
UTC|-1 month|1697321600
UTC|+1 year|1731622400
UTC|-1 year|1668464000
UTC|+1 hour|1700003600
UTC|+90 minutes|1700005400
UTC|+30 seconds|1700000030
UTC|+1 day ago|1699913600
UTC|2 days ago|1699827200
UTC|3 weeks ago|1698185600
UTC|1 month ago|1697321600
UTC|+1 week 2 days ago|1699222400
UTC|next day|1700086400
UTC|next week|1700518400
UTC|next month|1702592000
UTC|next year|1731622400
UTC|last day|1699913600
UTC|last week|1699308800
UTC|last month|1697321600
UTC|last year|1668464000
UTC|this week|1699913600
UTC|this month|1700000000
UTC|this year|1700000000
UTC|previous week|1699308800
UTC|next monday|1700438400
UTC|next tuesday|1700524800
UTC|next wednesday|1700006400
UTC|next thursday|1700092800
UTC|next friday|1700179200
UTC|next saturday|1700265600
UTC|next sunday|1700352000
UTC|last monday|1699833600
UTC|last friday|1699574400
UTC|last sunday|1699747200
UTC|this monday|1700438400
UTC|this friday|1700179200
UTC|monday|1700438400
UTC|tuesday|1699920000
UTC|wednesday|1700006400
UTC|thursday|1700092800
UTC|friday|1700179200
UTC|saturday|1700265600
UTC|sunday|1700352000
UTC|mon|1700438400
UTC|tue|1699920000
UTC|wed|1700006400
UTC|thu|1700092800
UTC|fri|1700179200
UTC|sat|1700265600
UTC|sun|1700352000
UTC|Monday|1700438400
UTC|FRIDAY|1700179200
UTC|monday next week|1700438400
UTC|tuesday next week|1700524800
UTC|sunday next week|1700956800
UTC|saturday this week|1700265600
UTC|monday this week|1699833600
UTC|sunday this week|1700352000
UTC|friday last week|1699574400
UTC|monday last week|1699228800
UTC|sunday last week|1699747200
UTC|monday previous week|1699228800
UTC|first monday of january 2022|1641168000
UTC|last friday of march|1680220800
UTC|last day of february|1677542400
UTC|last day of february 2021|1614470400
UTC|last day of feb|1677542400
UTC|last day of next month|1704060800
UTC|last day of this month|1701382400
UTC|last day of previous month|1698790400
UTC|first day of january|1672531200
UTC|first day of next month|1701468800
UTC|first day of last month|1696198400
UTC|first day of this month|1698876800
UTC|first day of next year|1730499200
UTC|first day of february 2024|1706745600
UTC|last day of february 2024|1709164800
UTC|first day of january 2021 noon|1609502400
UTC|first day of next month midnight|1701388800
UTC|last day of december|1703980800
UTC|first monday of next month|1701648000
UTC|second tuesday of march 2021|1615248000
UTC|third friday of march 2021|1616112000
UTC|fourth thursday of november 2023|1700697600
UTC|fifth monday of january 2023|1675036800
UTC|last wednesday of next month|1703635200
UTC|last sunday of march 2024 01:00|1711846800
UTC|last monday of february|1677456000
UTC|first sat of next month|1701475200
UTC|february|1676332800
UTC|feb|1676332800
UTC|january|1673654400
UTC|march|1678752000
UTC|april|1681430400
UTC|may|1684022400
UTC|june|1686700800
UTC|july|1689292800
UTC|august|1691971200
UTC|september|1694649600
UTC|sept|1694649600
UTC|october|1697241600
UTC|november|1699920000
UTC|december|1702512000
UTC|Feb 2021|1612137600
UTC|february 2021|1612137600
UTC|2021 february|1612137600
UTC|feb 29|1677628800
UTC|february 29 2024|1709164800
UTC|Feb 29, 2023|1677628800
UTC|Jan 5|1672876800
UTC|January 5th|1672876800
UTC|january 5th, 2020|1578182400
UTC|5 January|1672876800
UTC|5 Jan 2020|1578182400
UTC|5th January 2020|1578182400
UTC|1st of January|false
UTC|10 September 2000|968544000
UTC|10 September 2000 12:00|968587200
UTC|10-Sep-2000|968544000
UTC|10.09.2000|968544000
UTC|25.12.2020|1608854400
UTC|25.12.20|1608854400
UTC|25-12-2020|1608854400
UTC|12/25/2020|1608854400
UTC|12/25/20|1608854400
UTC|12/25|1703462400
UTC|1/2/2003|1041465600
UTC|2021/12/25|1640390400
UTC|2021-12-25|1640390400
UTC|2021-1-5|1609804800
UTC|21-12-25|1640390400
UTC|2021-12|1638316800
UTC|2021-12-25 10:00|1640426400
UTC|2021-12-25 10:00:15|1640426415
UTC|2021-12-25 10:00:15.5|1640426415
UTC|2021-12-25 10:00:15.123456|1640426415
UTC|2021-12-25T10:00:15|1640426415
UTC|2021-12-25T10:00:15Z|1640426415
UTC|2021-12-25T10:00:15+02:00|1640419215
UTC|2021-12-25T10:00:15-0500|1640444415
UTC|2021-12-25T10:00:15.5+01:00|1640422815
UTC|2021-12-25 10:00:15 UTC|1640426415
UTC|2021-12-25 10:00:15 GMT+2|1640419215
UTC|2021-12-25 10:00:15 EST|1640444415
UTC|2021-12-25 10:00:15 CEST|1640419215
UTC|2021-12-25 10:00 Europe/Paris|1640422800
UTC|2021-07-25 10:00 Europe/Paris|1627200000
UTC|2021-07-25 10:00 America/New_York|1627221600
UTC|2021-07-25 10:00 Asia/Tokyo|1627174800
UTC|2021-07-25 10:00 Australia/Sydney|1627171200
UTC|20211225|1640390400
UTC|20211225T100015|1640426415
UTC|20211225T10:00:15|1640426415
UTC|2021-W05|1612137600
UTC|2021W05|1612137600
UTC|2021-W05-3|1612310400
UTC|2021W053|1612310400
UTC|2021-W53-7|1641686400
UTC|2021.359|1640390400
UTC|2021359|1640390400
UTC|2020-366|1609372800
UTC|Sat, 30 Apr 2016 17:52:13 +0200|1462031533
UTC|Sat, 30 Apr 2016 17:52:13 GMT|1462038733
UTC|Saturday, 30-Apr-16 17:52:13 UTC|1462038733
UTC|30/Apr/2016:17:52:13 +0200|1462031533
UTC|2016:04:30 17:52:13|1462038733
UTC|@0|0
UTC|@86400|86400
UTC|@-86400|-86400
UTC|@1700000000|1700000000
UTC|@1700000000.5|1700000000
UTC|@-1.5|-2
UTC|@1700000000.123456|1700000000
UTC|10pm|1699999200
UTC|10 pm|1699999200
UTC|10:30pm|1700001000
UTC|10:30 pm|1700001000
UTC|10:30:15 pm|1700001015
UTC|10:30 PM|1700001000
UTC|10.30pm|1700001000
UTC|12am|1699920000
UTC|12pm|1699963200
UTC|12:30am|1699921800
UTC|12:30pm|1699965000
UTC|0:30am|false
UTC|1am|1699923600
UTC|11:59:59 pm|1700006399
UTC|10:30|1699957800
UTC|10:30:15|1699957815
UTC|10.30|1699957800
UTC|10:30:15.5|1699957815
UTC|T10:30|1699957800
UTC|t10:30:15|1699957815
UTC|1030|1699957800
UTC|t1030|1699957800
UTC|103015|1699957815
UTC|22:00|1699999200
UTC|23:59:60|1700006400
UTC|24:00|1700006400
UTC|00:00:60|1699920060
UTC|25:00|false
UTC|10:61|false
UTC|back of 7pm|1699989300
UTC|front of 7pm|1699987500
UTC|back of 19|1699989300
UTC|front of 19|1699987500
UTC|Dec 25 10:00|1703498400
UTC|Dec 25 10:00:15|1703498415
UTC|Dec 25 10pm|false
UTC|dec 25 2021 10:00|1640426400
UTC|December 25, 2021 10:00pm|1640469600
UTC|Dec 25 2021|1640390400
UTC|25 Dec 2021 10:00|1640426400
UTC|25 dec|1703462400
UTC|25dec|1703462400
UTC|25 december 2021 10:00:15 +0100|1640422815
UTC|2021-02-30|1614643200
UTC|2021-02-29|1614556800
UTC|2021-13-01|false
UTC|2021-00-10|1607558400
UTC|0000-00-00|-62169984000
UTC|0000-00-00 00:00:00|-62169984000
UTC|1970-01-01|0
UTC|1969-12-31 23:59:59|-1
UTC|1900-01-01|-2208988800
UTC|1800-06-15|-5350406400
UTC|2038-01-19 03:14:08|2147483648
UTC|2100-12-31|4133894400
UTC|9999-12-31|253402214400
UTC|0001-01-01|-62135596800
UTC|-0001-01-01|-62198755200
UTC|+2021-01-01|1609459200
UTC|+10000-01-01|253402300800
UTC|weekday|1700438400
UTC|weekdays|1700438400
UTC|+1 weekday|1700086400
UTC|+3 weekdays|1700259200
UTC|-1 weekday|1699913600
UTC|-3 weekdays|1699568000
UTC|+5 weekdays|1700604800
UTC|+10 weekdays|1701209600
UTC|5 weekdays ago|1699395200
UTC|next weekday|1700006400
UTC|last weekday|1699833600
UTC|1 January|1672531200
UTC|1 jan|1672531200
UTC|jan 1|1672531200
UTC|Jan-01-2021|1609459200
UTC|2021-Jan-01|1609459200
UTC|01-Jan-2021|1609459200
UTC|1 fortnight ago|1698790400
UTC|+1 fortnight|1701209600
UTC|+1 sec|1700000001
UTC|+1 min|1700000060
UTC|+2 mins|1700000120
UTC|+1 usec|1700000000
UTC|+500 msec|1700000000
UTC|+1 ms|1700000000
UTC|-1 microsecond|1699999999
UTC|1 day 2 hours|1700093600
UTC|+1day|1700086400
UTC|+1 DAY|1700086400
UTC|1day|1700086400
UTC|-1.5 day|1700435600
UTC|++1 day|1700086400
UTC|+-1 day|1699913600
UTC|--1 day|1700086400
UTC|+ 1 day|1700086400
UTC|1 week ago monday|1699833600
UTC|monday 10:00|1700474400
UTC|monday 10am|1700474400
UTC|next monday 10:00|1700474400
UTC|last friday 5pm|1699635600
UTC|friday 17:00 next week|1700845200
UTC|tomorrow noon|1700049600
UTC|tomorrow midnight|1700006400
UTC|yesterday 14:00|1699884000
UTC|today 00:00|1699920000
UTC|now + 1 day|1700086400
UTC|now +1 week|1700604800
UTC|+1 week now|1700604800
UTC|2021-12-25 +1 day|1640476800
UTC|2021-12-25 next month|1643068800
UTC|2021-12-25 last day of|1640908800
UTC|2021-12-31 +1 month|1643587200
UTC|2021-01-31 +1 month|1614729600
UTC|2024-02-29 +1 year|1740787200
UTC|2024-02-29 -1 year|1677628800
UTC|2021-03-31 -1 month|1614729600
UTC|last day of 2021-02|1614470400
UTC|first day of 2021-02-15|1612137600
UTC|sat next week|1700870400
UTC|sun last week|1699747200
UTC|tuesday 12:00 this week|1699963200
UTC|UTC|1700000000
UTC|GMT|1700000000
UTC|EST|1700018000
UTC|PST|1700028800
UTC|CET|1699996400
UTC|Z|1700000000
UTC|z|1700000000
UTC|+0200|1699992800
UTC|-05:00|1700018000
UTC|+02:30|1699991000
UTC|GMT+3|1699989200
UTC|America/New_York|1700018000
UTC|Europe/London|1700000000
UTC|europe/paris|false
UTC|EUROPE/PARIS|false
UTC|utc|1700000000
UTC|Utc|1700000000
UTC|10:00 UTC|1699956000
UTC|10:00 EST|1699974000
UTC|10:00 +0100|1699952400
UTC|10:00 Europe/Paris|1699952400
UTC|10:00 europe/paris|false
UTC|10:00 PST|1699984800
UTC|10:00 Z|1699956000
UTC|foo|false
UTC|garbage|false
UTC|yesterday foo|false
UTC|foo bar|false
UTC|12345|false
UTC|99999|false
UTC|1|false
UTC|123|false
UTC|2021|1699993260
UTC|1999|942617600
UTC|21|false
UTC|0|false
UTC|00|false
UTC|2021 12 25|false
UTC|Dec|1702512000
UTC|12|false
UTC|25|false
UTC|25th|false
UTC|the|false
UTC|and|false
UTC|of|false
UTC|next|false
UTC|last|false
UTC|this|false
UTC|first|false
UTC|second|false
UTC|tomorrow tomorrow|1700006400
UTC|now now|1700000000
UTC|2021-12-25 2021-12-26|false
UTC|10:00 11:00|false
UTC|10:00 UTC UTC|1699956000
UTC|UTC UTC|1700000000
UTC|UTC EST|1700000000
UTC|UTC EST CET|false
UTC|@123 @456|-62169983877
UTC|@abc|false
UTC|@|false
UTC|.|1700000000
UTC|,|1700000000
UTC|;|false
UTC|//|false
UTC|--|false
UTC|(|false
UTC|)|false
UTC|(UTC)|1700000000
UTC|(EST)|1700018000
UTC|2021-12-25 (UTC)|1640390400
UTC|10:00 (EST)|1699974000
UTC|2021-12-25 10:00 (Europe/Paris)|false
UTC|1 day  ago|1699913600
UTC|+1  day|1700086400
UTC|+1	day|1700086400
UTC|	2021-12-25|1640390400
UTC|  tomorrow|1700006400
UTC|yesterday,tomorrow|1700006400
UTC|tomorrow, noon|1700049600
UTC|tomorrow . noon|1700049600
UTC|Saturday 15 Dec 2018|1544832000
UTC|Mon, 15 Aug 2005 15:52:01 +0000|1124121121
UTC|15 Aug 2005 15:52:01 +0000|1124121121
UTC|Monday, 15-Aug-05 15:52:01 UTC|1124121121
UTC|Mon Aug 15 15:52:01 2005|1124121121
UTC|Mon Aug 15 15:52:01 UTC 2005|1124121121
UTC|2005-08-15T15:52:01+00:00|1124121121
UTC|2005-08-15T15:52:01.000+00:00|1124121121
UTC|1 Jan 70|0
UTC|1 Jan 69|3124224000
UTC|1 Jan 99|915148800
UTC|1 Jan 00|946684800
UTC|1/1/70|0
UTC|1/1/69|3124224000
UTC|70-01-01|0
UTC|69-01-01|3124224000
UTC|00-01-01|946684800
UTC|99-12-31|946598400
UTC|tenth day|1700864000
UTC|twelfth month|1731622400
UTC|eighth day|1700691200
UTC|next eight|false
UTC|+1 eight|1699996400
UTC|monday +1 week|1701043200
UTC|friday next week 12:00|1700827200
UTC|next month first day|1702678400
UTC|first day|1700086400
UTC|last day|1699913600
UTC|first day of|1698876800
UTC|last day of|1701382400
UTC|first monday|1700438400
UTC|first monday of|1699228800
UTC|tomorrow first day of next month|1701388800
UTC|noon first day of january|1672574400
UTC|sixth sunday of 2021|1702239660
UTC|seventh monday of may|1686528000
UTC|last tue of nov 2021|1638230400
UTC|last Sat of Oct|1698451200
UTC|2 monday ago|1698704000
UTC|+2 mondays|1701123200
UTC|-2 fridays|1699049600
UTC|2 sundays|1701036800
UTC|next 3 days|false
UTC|3 days next|false
UTC|+1 month last day of|1704060800
UTC|+1 month first day of|1701468800
UTC|last day of +1 month|1704060800
UTC|first day of -1 month|1696198400
UTC|monday first day of next month|1701388800
Europe/Paris|now|1700000000
Europe/Paris|today|1699916400
Europe/Paris|midnight|1699916400
Europe/Paris|noon|1699959600
Europe/Paris|tomorrow|1700002800
Europe/Paris|yesterday|1699830000
Europe/Paris|yesterday noon|1699873200
Europe/Paris|tomorrow 14:30|1700055000
Europe/Paris|noon tomorrow|1700002800
Europe/Paris|midnight tomorrow|1700002800
Europe/Paris|today 5pm|1699977600
Europe/Paris|+1 day|1700086400
Europe/Paris|-1 day|1699913600
Europe/Paris|+1 week|1700604800
Europe/Paris|+2 weeks|1701209600
Europe/Paris|+1 week 2 days|1700777600
Europe/Paris|+1 week 2 days 4 hours 2 seconds|1700792002
Europe/Paris|+1 month|1702592000
Europe/Paris|-1 month|1697318000
Europe/Paris|+1 year|1731622400
Europe/Paris|-1 year|1668464000
Europe/Paris|+1 hour|1700003600
Europe/Paris|+90 minutes|1700005400
Europe/Paris|+30 seconds|1700000030
Europe/Paris|+1 day ago|1699913600
Europe/Paris|2 days ago|1699827200
Europe/Paris|3 weeks ago|1698182000
Europe/Paris|1 month ago|1697318000
Europe/Paris|+1 week 2 days ago|1699222400
Europe/Paris|next day|1700086400
Europe/Paris|next week|1700518400
Europe/Paris|next month|1702592000
Europe/Paris|next year|1731622400
Europe/Paris|last day|1699913600
Europe/Paris|last week|1699308800
Europe/Paris|last month|1697318000
Europe/Paris|last year|1668464000
Europe/Paris|this week|1699913600
Europe/Paris|this month|1700000000
Europe/Paris|this year|1700000000
Europe/Paris|previous week|1699308800
Europe/Paris|next monday|1700434800
Europe/Paris|next tuesday|1700521200
Europe/Paris|next wednesday|1700002800
Europe/Paris|next thursday|1700089200
Europe/Paris|next friday|1700175600
Europe/Paris|next saturday|1700262000
Europe/Paris|next sunday|1700348400
Europe/Paris|last monday|1699830000
Europe/Paris|last friday|1699570800
Europe/Paris|last sunday|1699743600
Europe/Paris|this monday|1700434800
Europe/Paris|this friday|1700175600
Europe/Paris|monday|1700434800
Europe/Paris|tuesday|1699916400
Europe/Paris|wednesday|1700002800
Europe/Paris|thursday|1700089200
Europe/Paris|friday|1700175600
Europe/Paris|saturday|1700262000
Europe/Paris|sunday|1700348400
Europe/Paris|mon|1700434800
Europe/Paris|tue|1699916400
Europe/Paris|wed|1700002800
Europe/Paris|thu|1700089200
Europe/Paris|fri|1700175600
Europe/Paris|sat|1700262000
Europe/Paris|sun|1700348400
Europe/Paris|Monday|1700434800
Europe/Paris|FRIDAY|1700175600
Europe/Paris|monday next week|1700434800
Europe/Paris|tuesday next week|1700521200
Europe/Paris|sunday next week|1700953200
Europe/Paris|saturday this week|1700262000
Europe/Paris|monday this week|1699830000
Europe/Paris|sunday this week|1700348400
Europe/Paris|friday last week|1699570800
Europe/Paris|monday last week|1699225200
Europe/Paris|sunday last week|1699743600
Europe/Paris|monday previous week|1699225200
Europe/Paris|first monday of january 2022|1641164400
Europe/Paris|last friday of march|1680213600
Europe/Paris|last day of february|1677538800
Europe/Paris|last day of february 2021|1614466800
Europe/Paris|last day of feb|1677538800
Europe/Paris|last day of next month|1704060800
Europe/Paris|last day of this month|1701382400
Europe/Paris|last day of previous month|1698790400
Europe/Paris|first day of january|1672527600
Europe/Paris|first day of next month|1701468800
Europe/Paris|first day of last month|1696194800
Europe/Paris|first day of this month|1698876800
Europe/Paris|first day of next year|1730499200
Europe/Paris|first day of february 2024|1706742000
Europe/Paris|last day of february 2024|1709161200
Europe/Paris|first day of january 2021 noon|1609498800
Europe/Paris|first day of next month midnight|1701385200
Europe/Paris|last day of december|1703977200
Europe/Paris|first monday of next month|1701644400
Europe/Paris|second tuesday of march 2021|1615244400
Europe/Paris|third friday of march 2021|1616108400
Europe/Paris|fourth thursday of november 2023|1700694000
Europe/Paris|fifth monday of january 2023|1675033200
Europe/Paris|last wednesday of next month|1703631600
Europe/Paris|last sunday of march 2024 01:00|1711843200
Europe/Paris|last monday of february|1677452400
Europe/Paris|first sat of next month|1701471600
Europe/Paris|february|1676329200
Europe/Paris|feb|1676329200
Europe/Paris|january|1673650800
Europe/Paris|march|1678748400
Europe/Paris|april|1681423200
Europe/Paris|may|1684015200
Europe/Paris|june|1686693600
Europe/Paris|july|1689285600
Europe/Paris|august|1691964000
Europe/Paris|september|1694642400
Europe/Paris|sept|1694642400
Europe/Paris|october|1697234400
Europe/Paris|november|1699916400
Europe/Paris|december|1702508400
Europe/Paris|Feb 2021|1612134000
Europe/Paris|february 2021|1612134000
Europe/Paris|2021 february|1612134000
Europe/Paris|feb 29|1677625200
Europe/Paris|february 29 2024|1709161200
Europe/Paris|Feb 29, 2023|1677625200
Europe/Paris|Jan 5|1672873200
Europe/Paris|January 5th|1672873200
Europe/Paris|january 5th, 2020|1578178800
Europe/Paris|5 January|1672873200
Europe/Paris|5 Jan 2020|1578178800
Europe/Paris|5th January 2020|1578178800
Europe/Paris|1st of January|false
Europe/Paris|10 September 2000|968536800
Europe/Paris|10 September 2000 12:00|968580000
Europe/Paris|10-Sep-2000|968536800
Europe/Paris|10.09.2000|968536800
Europe/Paris|25.12.2020|1608850800
Europe/Paris|25.12.20|1608850800
Europe/Paris|25-12-2020|1608850800
Europe/Paris|12/25/2020|1608850800
Europe/Paris|12/25/20|1608850800
Europe/Paris|12/25|1703458800
Europe/Paris|1/2/2003|1041462000
Europe/Paris|2021/12/25|1640386800
Europe/Paris|2021-12-25|1640386800
Europe/Paris|2021-1-5|1609801200
Europe/Paris|21-12-25|1640386800
Europe/Paris|2021-12|1638313200
Europe/Paris|2021-12-25 10:00|1640422800
Europe/Paris|2021-12-25 10:00:15|1640422815
Europe/Paris|2021-12-25 10:00:15.5|1640422815
Europe/Paris|2021-12-25 10:00:15.123456|1640422815
Europe/Paris|2021-12-25T10:00:15|1640422815
Europe/Paris|2021-12-25T10:00:15Z|1640426415
Europe/Paris|2021-12-25T10:00:15+02:00|1640419215
Europe/Paris|2021-12-25T10:00:15-0500|1640444415
Europe/Paris|2021-12-25T10:00:15.5+01:00|1640422815
Europe/Paris|2021-12-25 10:00:15 UTC|1640426415
Europe/Paris|2021-12-25 10:00:15 GMT+2|1640419215
Europe/Paris|2021-12-25 10:00:15 EST|1640444415
Europe/Paris|2021-12-25 10:00:15 CEST|1640419215
Europe/Paris|2021-12-25 10:00 Europe/Paris|1640422800
Europe/Paris|2021-07-25 10:00 Europe/Paris|1627200000
Europe/Paris|2021-07-25 10:00 America/New_York|1627221600
Europe/Paris|2021-07-25 10:00 Asia/Tokyo|1627174800
Europe/Paris|2021-07-25 10:00 Australia/Sydney|1627171200
Europe/Paris|20211225|1640386800
Europe/Paris|20211225T100015|1640422815
Europe/Paris|20211225T10:00:15|1640422815
Europe/Paris|2021-W05|1612134000
Europe/Paris|2021W05|1612134000
Europe/Paris|2021-W05-3|1612306800
Europe/Paris|2021W053|1612306800
Europe/Paris|2021-W53-7|1641682800
Europe/Paris|2021.359|1640386800
Europe/Paris|2021359|1640386800
Europe/Paris|2020-366|1609369200
Europe/Paris|Sat, 30 Apr 2016 17:52:13 +0200|1462031533
Europe/Paris|Sat, 30 Apr 2016 17:52:13 GMT|1462038733
Europe/Paris|Saturday, 30-Apr-16 17:52:13 UTC|1462038733
Europe/Paris|30/Apr/2016:17:52:13 +0200|1462031533
Europe/Paris|2016:04:30 17:52:13|1462031533
Europe/Paris|@0|0
Europe/Paris|@86400|86400
Europe/Paris|@-86400|-86400
Europe/Paris|@1700000000|1700000000
Europe/Paris|@1700000000.5|1700000000
Europe/Paris|@-1.5|-2
Europe/Paris|@1700000000.123456|1700000000
Europe/Paris|10pm|1699995600
Europe/Paris|10 pm|1699995600
Europe/Paris|10:30pm|1699997400
Europe/Paris|10:30 pm|1699997400
Europe/Paris|10:30:15 pm|1699997415
Europe/Paris|10:30 PM|1699997400
Europe/Paris|10.30pm|1699997400
Europe/Paris|12am|1699916400
Europe/Paris|12pm|1699959600
Europe/Paris|12:30am|1699918200
Europe/Paris|12:30pm|1699961400
Europe/Paris|0:30am|false
Europe/Paris|1am|1699920000
Europe/Paris|11:59:59 pm|1700002799
Europe/Paris|10:30|1699954200
Europe/Paris|10:30:15|1699954215
Europe/Paris|10.30|1699954200
Europe/Paris|10:30:15.5|1699954215
Europe/Paris|T10:30|1699954200
Europe/Paris|t10:30:15|1699954215
Europe/Paris|1030|1699954200
Europe/Paris|t1030|1699954200
Europe/Paris|103015|1699954215
Europe/Paris|22:00|1699995600
Europe/Paris|23:59:60|1700002800
Europe/Paris|24:00|1700002800
Europe/Paris|00:00:60|1699916460
Europe/Paris|25:00|false
Europe/Paris|10:61|false
Europe/Paris|back of 7pm|1699985700
Europe/Paris|front of 7pm|1699983900
Europe/Paris|back of 19|1699985700
Europe/Paris|front of 19|1699983900
Europe/Paris|Dec 25 10:00|1703494800
Europe/Paris|Dec 25 10:00:15|1703494815
Europe/Paris|Dec 25 10pm|false
Europe/Paris|dec 25 2021 10:00|1640422800
Europe/Paris|December 25, 2021 10:00pm|1640466000
Europe/Paris|Dec 25 2021|1640386800
Europe/Paris|25 Dec 2021 10:00|1640422800
Europe/Paris|25 dec|1703458800
Europe/Paris|25dec|1703458800
Europe/Paris|25 december 2021 10:00:15 +0100|1640422815
Europe/Paris|2021-02-30|1614639600
Europe/Paris|2021-02-29|1614553200
Europe/Paris|2021-13-01|false
Europe/Paris|2021-00-10|1607554800
Europe/Paris|0000-00-00|-62169984561
Europe/Paris|0000-00-00 00:00:00|-62169984561
Europe/Paris|1970-01-01|-3600
Europe/Paris|1969-12-31 23:59:59|-3601
Europe/Paris|1900-01-01|-2208989361
Europe/Paris|1800-06-15|-5350406961
Europe/Paris|2038-01-19 03:14:08|2147480048
Europe/Paris|2100-12-31|4133890800
Europe/Paris|9999-12-31|253402210800
Europe/Paris|0001-01-01|-62135597361
Europe/Paris|-0001-01-01|-62198755761
Europe/Paris|+2021-01-01|1609455600
Europe/Paris|+10000-01-01|253402297200
Europe/Paris|weekday|1700434800
Europe/Paris|weekdays|1700434800
Europe/Paris|+1 weekday|1700086400
Europe/Paris|+3 weekdays|1700259200
Europe/Paris|-1 weekday|1699913600
Europe/Paris|-3 weekdays|1699568000
Europe/Paris|+5 weekdays|1700604800
Europe/Paris|+10 weekdays|1701209600
Europe/Paris|5 weekdays ago|1699395200
Europe/Paris|next weekday|1700002800
Europe/Paris|last weekday|1699830000
Europe/Paris|1 January|1672527600
Europe/Paris|1 jan|1672527600
Europe/Paris|jan 1|1672527600
Europe/Paris|Jan-01-2021|1609455600
Europe/Paris|2021-Jan-01|1609455600
Europe/Paris|01-Jan-2021|1609455600
Europe/Paris|1 fortnight ago|1698790400
Europe/Paris|+1 fortnight|1701209600
Europe/Paris|+1 sec|1700000001
Europe/Paris|+1 min|1700000060
Europe/Paris|+2 mins|1700000120
Europe/Paris|+1 usec|1700000000
Europe/Paris|+500 msec|1700000000
Europe/Paris|+1 ms|1700000000
Europe/Paris|-1 microsecond|1699999999
Europe/Paris|1 day 2 hours|1700093600
Europe/Paris|+1day|1700086400
Europe/Paris|+1 DAY|1700086400
Europe/Paris|1day|1700086400
Europe/Paris|-1.5 day|1700439200
Europe/Paris|++1 day|1700086400
Europe/Paris|+-1 day|1699913600
Europe/Paris|--1 day|1700086400
Europe/Paris|+ 1 day|1700086400
Europe/Paris|1 week ago monday|1699830000
Europe/Paris|monday 10:00|1700470800
Europe/Paris|monday 10am|1700470800
Europe/Paris|next monday 10:00|1700470800
Europe/Paris|last friday 5pm|1699632000
Europe/Paris|friday 17:00 next week|1700841600
Europe/Paris|tomorrow noon|1700046000
Europe/Paris|tomorrow midnight|1700002800
Europe/Paris|yesterday 14:00|1699880400
Europe/Paris|today 00:00|1699916400
Europe/Paris|now + 1 day|1700086400
Europe/Paris|now +1 week|1700604800
Europe/Paris|+1 week now|1700604800
Europe/Paris|2021-12-25 +1 day|1640473200
Europe/Paris|2021-12-25 next month|1643065200
Europe/Paris|2021-12-25 last day of|1640905200
Europe/Paris|2021-12-31 +1 month|1643583600
Europe/Paris|2021-01-31 +1 month|1614726000
Europe/Paris|2024-02-29 +1 year|1740783600
Europe/Paris|2024-02-29 -1 year|1677625200
Europe/Paris|2021-03-31 -1 month|1614726000
Europe/Paris|last day of 2021-02|1614466800
Europe/Paris|first day of 2021-02-15|1612134000
Europe/Paris|sat next week|1700866800
Europe/Paris|sun last week|1699743600
Europe/Paris|tuesday 12:00 this week|1699959600
Europe/Paris|UTC|1700003600
Europe/Paris|GMT|1700003600
Europe/Paris|EST|1700021600
Europe/Paris|PST|1700032400
Europe/Paris|CET|1700000000
Europe/Paris|Z|1700003600
Europe/Paris|z|1700003600
Europe/Paris|+0200|1699996400
Europe/Paris|-05:00|1700021600
Europe/Paris|+02:30|1699994600
Europe/Paris|GMT+3|1699992800
Europe/Paris|America/New_York|1700021600
Europe/Paris|Europe/London|1700003600
Europe/Paris|europe/paris|false
Europe/Paris|EUROPE/PARIS|false
Europe/Paris|utc|1700003600
Europe/Paris|Utc|1700003600
Europe/Paris|10:00 UTC|1699956000
Europe/Paris|10:00 EST|1699974000
Europe/Paris|10:00 +0100|1699952400
Europe/Paris|10:00 Europe/Paris|1699952400
Europe/Paris|10:00 europe/paris|false
Europe/Paris|10:00 PST|1699984800
Europe/Paris|10:00 Z|1699956000
Europe/Paris|foo|false
Europe/Paris|garbage|false
Europe/Paris|yesterday foo|false
Europe/Paris|foo bar|false
Europe/Paris|12345|false
Europe/Paris|99999|false
Europe/Paris|1|false
Europe/Paris|123|false
Europe/Paris|2021|1699989660
Europe/Paris|1999|942617600
Europe/Paris|21|false
Europe/Paris|0|false
Europe/Paris|00|false
Europe/Paris|2021 12 25|false
Europe/Paris|Dec|1702508400
Europe/Paris|12|false
Europe/Paris|25|false
Europe/Paris|25th|false
Europe/Paris|the|false
Europe/Paris|and|false
Europe/Paris|of|false
Europe/Paris|next|false
Europe/Paris|last|false
Europe/Paris|this|false
Europe/Paris|first|false
Europe/Paris|second|false
Europe/Paris|tomorrow tomorrow|1700002800
Europe/Paris|now now|1700000000
Europe/Paris|2021-12-25 2021-12-26|false
Europe/Paris|10:00 11:00|false
Europe/Paris|10:00 UTC UTC|1699956000
Europe/Paris|UTC UTC|1700003600
Europe/Paris|UTC EST|1700003600
Europe/Paris|UTC EST CET|false
Europe/Paris|@123 @456|-62169983877
Europe/Paris|@abc|false
Europe/Paris|@|false
Europe/Paris|.|1700000000
Europe/Paris|,|1700000000
Europe/Paris|;|false
Europe/Paris|//|false
Europe/Paris|--|false
Europe/Paris|(|false
Europe/Paris|)|false
Europe/Paris|(UTC)|1700003600
Europe/Paris|(EST)|1700021600
Europe/Paris|2021-12-25 (UTC)|1640390400
Europe/Paris|10:00 (EST)|1699974000
Europe/Paris|2021-12-25 10:00 (Europe/Paris)|false
Europe/Paris|1 day  ago|1699913600
Europe/Paris|+1  day|1700086400
Europe/Paris|+1	day|1700086400
Europe/Paris|	2021-12-25|1640386800
Europe/Paris|  tomorrow|1700002800
Europe/Paris|yesterday,tomorrow|1700002800
Europe/Paris|tomorrow, noon|1700046000
Europe/Paris|tomorrow . noon|1700046000
Europe/Paris|Saturday 15 Dec 2018|1544828400
Europe/Paris|Mon, 15 Aug 2005 15:52:01 +0000|1124121121
Europe/Paris|15 Aug 2005 15:52:01 +0000|1124121121
Europe/Paris|Monday, 15-Aug-05 15:52:01 UTC|1124121121
Europe/Paris|Mon Aug 15 15:52:01 2005|1124113921
Europe/Paris|Mon Aug 15 15:52:01 UTC 2005|1124121121
Europe/Paris|2005-08-15T15:52:01+00:00|1124121121
Europe/Paris|2005-08-15T15:52:01.000+00:00|1124121121
Europe/Paris|1 Jan 70|-3600
Europe/Paris|1 Jan 69|3124220400
Europe/Paris|1 Jan 99|915145200
Europe/Paris|1 Jan 00|946681200
Europe/Paris|1/1/70|-3600
Europe/Paris|1/1/69|3124220400
Europe/Paris|70-01-01|-3600
Europe/Paris|69-01-01|3124220400
Europe/Paris|00-01-01|946681200
Europe/Paris|99-12-31|946594800
Europe/Paris|tenth day|1700864000
Europe/Paris|twelfth month|1731622400
Europe/Paris|eighth day|1700691200
Europe/Paris|next eight|false
Europe/Paris|+1 eight|1700000000
Europe/Paris|monday +1 week|1701039600
Europe/Paris|friday next week 12:00|1700823600
Europe/Paris|next month first day|1702678400
Europe/Paris|first day|1700086400
Europe/Paris|last day|1699913600
Europe/Paris|first day of|1698876800
Europe/Paris|last day of|1701382400
Europe/Paris|first monday|1700434800
Europe/Paris|first monday of|1699225200
Europe/Paris|tomorrow first day of next month|1701385200
Europe/Paris|noon first day of january|1672570800
Europe/Paris|sixth sunday of 2021|1702236060
Europe/Paris|seventh monday of may|1686520800
Europe/Paris|last tue of nov 2021|1638226800
Europe/Paris|last Sat of Oct|1698444000
Europe/Paris|2 monday ago|1698704000
Europe/Paris|+2 mondays|1701123200
Europe/Paris|-2 fridays|1699049600
Europe/Paris|2 sundays|1701036800
Europe/Paris|next 3 days|false
Europe/Paris|3 days next|false
Europe/Paris|+1 month last day of|1704060800
Europe/Paris|+1 month first day of|1701468800
Europe/Paris|last day of +1 month|1704060800
Europe/Paris|first day of -1 month|1696194800
Europe/Paris|monday first day of next month|1701385200
"####;
