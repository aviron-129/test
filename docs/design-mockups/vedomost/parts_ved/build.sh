build () 
{ 
    n=$1;
    title=$2;
    { 
        printf '<!doctype html>\n<html lang="ru">\n<head>\n<meta charset="utf-8">\n<title>%s</title>\n<script src="./support.js"></script>\n</head>\n<body>\n<x-dc>\n' "$title";
        cat parts/helmet.html parts/$n.body.html;
        printf '</x-dc>\n';
        cat parts/$n.script.html;
        printf '</body>\n</html>\n'
    } > project/$n.dc.html;
    wc -c project/$n.dc.html
}
