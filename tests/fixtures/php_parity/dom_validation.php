<?php
set_error_handler(function (int $no, string $message): bool { echo "  [$no] $message\n"; return true; });
$xsd = '<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:element name="a"><xs:complexType><xs:sequence><xs:element name="b" type="xs:int" default="7"/></xs:sequence><xs:attribute name="k" default="v"/></xs:complexType></xs:element></xs:schema>';
$rng = '<element name="a" xmlns="http://relaxng.org/ns/structure/1.0"><element name="b"><text/></element></element>';
function errors(): void {
    foreach (libxml_get_errors() as $e) echo '  ', json_encode([$e->level, $e->code, $e->line, $e->column, $e->message, str_replace(getcwd(), '', $e->file)]), "\n";
    libxml_clear_errors();
}
file_put_contents('s.xsd', $xsd); file_put_contents('s.rng', $rng);
file_put_contents('inc.xsd', '<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:include schemaLocation="s.xsd"/></xs:schema>');
$docs = ["<a><b>1</b></a>", '<a/>', "<a>\n<b>x</b></a>", "<c/>", "<!DOCTYPE a [<!ELEMENT a (b)><!ELEMENT b (#PCDATA)>]>\n<a>x</a>", "<!DOCTYPE a [<!ELEMENT a (b)><!ELEMENT b (#PCDATA)>]>\n<a><b>3</b></a>"];
foreach ([true, false] as $internal) {
    libxml_use_internal_errors($internal);
    foreach ($docs as $x) {
        $d = new DOMDocument; $d->loadXML($x);
        foreach ([['schemaValidateSource', $xsd], ['schemaValidate', 's.xsd'], ['schemaValidate', getcwd().'/inc.xsd'], ['relaxNGValidateSource', $rng], ['relaxNGValidate', './s.rng'], ['validate']] as $call) {
            $m = array_shift($call); echo $m, ' '; var_dump($d->$m(...$call)); errors();
        }
    }
    echo "-- grammars\n";
    foreach (['<bad', '<bad/>', '<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:element name="a" type="nope"/></xs:schema>'] as $bad) {
        var_dump($d->schemaValidateSource($bad)); errors();
        var_dump($d->relaxNGValidateSource($bad)); errors();
    }
    var_dump($d->schemaValidate('/nope.xsd')); errors();
    var_dump($d->relaxNGValidate('/nope.rng')); errors();
    echo "-- built\n";
    $d = new DOMDocument; var_dump($d->schemaValidateSource($xsd)); errors(); var_dump($d->validate()); errors(); var_dump($d->relaxNGValidateSource($rng)); errors();
    $a = $d->appendChild($d->createElement('a')); $a->appendChild($d->createElement('b', 'x'));
    var_dump($d->schemaValidateSource($xsd)); errors();
    $d->loadXML('<a/>'); $d->documentElement->appendChild($d->createElement('b', '12')); var_dump($d->schemaValidateSource($xsd)); errors();
    var_dump($d->schemaValidateSource($xsd, LIBXML_SCHEMA_CREATE)); echo $d->saveXML();
    echo "-- on parse\n";
    $d = new DOMDocument; $d->validateOnParse = true;
    var_dump($d->loadXML($docs[4])); errors(); var_dump($d->loadXML($docs[5])); errors();
    // The message has no line end: php lists it but prints nothing.
    var_dump($d->loadXML('<r/>')); errors();
}
foreach (['schemaValidateSource', 'schemaValidate', 'relaxNGValidateSource', 'relaxNGValidate'] as $m) foreach (['', "a\0b"] as $v) {
    if ($v && str_ends_with($m, 'Source')) continue;
    try { $d->$m($v); } catch (ValueError $e) { echo $e->getMessage(), "\n"; }
}
unlink('s.xsd'); unlink('s.rng'); unlink('inc.xsd');
$d = new DOMDocument; var_dump($d->documentURI); $d->loadXML('<a/>');
$here = getcwd(); chdir('/'); echo str_replace($here, 'CWD', $d->documentURI), "\n"; chdir($here);
